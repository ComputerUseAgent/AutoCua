"""LLM Provider module for managing different language model providers"""

import os
import sys
import threading

from ..utils.tls import TLSError, is_cert_error, message as tls_message, os_context

# (connect, read) seconds for every provider HTTP call.
#
# `requests` defaults BOTH halves to None, which means block forever: a
# provider that accepts the TCP+TLS handshake and then goes silent hangs the
# agent with no way out but killing the process — the retry ladder never runs
# and the Stop flag is never read again.
#
# The read half is a bound on ONE socket read, not a cap on the whole request,
# and that distinction is the point: these calls are non-streaming, so the
# provider sends nothing at all while the model is still generating. A short
# total cap would kill a slow reasoning response seconds before it landed; a
# generous per-read bound only fires once the socket has genuinely gone quiet.
#
# Every provider call but the coder's (CODER_HTTP_TIMEOUT below) and Ollama's
# (ollama/service.py READ_TIMEOUT: a model on this machine reads a long
# prompt slowly) uses it, on every platform and in the browser agent: the
# requests ones as is, OpenAI as Timeout(180, connect=15) and Gemini as one
# 180 s figure (its SDK has no separate connect bound, see google/service.py).
# Each provider object posts through its own requests.Session, so the
# connection is kept from one step to the next.
LLM_HTTP_TIMEOUT = (15, 180)

# The coder and its subagents (cli_agent=True: only AutoCua/coder builds a
# provider that way) wait longer and may write longer, and each model's
# table entry states its coder settings next to its normal ones:
# coder_effort (or coder_<the table's level field>), coder_tool_choice,
# coder_thinking. Every other agent keeps LLM_HTTP_TIMEOUT and the table's
# normal fields. max_tokens is one number per model, for all of them;
# CODER_MAX_TOKENS is the coder's for a model that has no table entry.
CODER_HTTP_TIMEOUT = (15, 600)
CODER_MAX_TOKENS = 32768


def http_timeout(cli_agent: bool):
    """(connect, read) seconds for one provider call."""
    return CODER_HTTP_TIMEOUT if cli_agent else LLM_HTTP_TIMEOUT


def out_cap(cli_agent: bool, default: int, info: dict = None,
            coder_default: int = CODER_MAX_TOKENS) -> int:
    """The output cap: the table entry's `max_tokens`, the same for every
    agent and the coder. A model with no entry (a typed name) gets `default`,
    and `coder_default` in the coder."""
    return (info or {}).get("max_tokens") or (coder_default if cli_agent else default)


# A thread that calls the model at a thinking level of its own keeps the model's
# entry at that level here, as `entry`: the image-to-text agent, which works
# beside the run on the same model at its lowest (image_to_text/service.rs).
OWN_LEVEL = threading.local()


def entry_value(info: dict, key: str, cli_agent: bool):
    """One setting of a model's table entry for this caller: the coder
    (cli_agent) reads `coder_<key>` when the entry has one; every other
    agent, and the coder when there is none, reads `<key>`. A thread with a
    level of its own (OWN_LEVEL) reads its own entry of that model."""
    info = info or {}
    own = getattr(OWN_LEVEL, "entry", None)
    if own and own.get("api_name") == info.get("api_name"):
        info = own
    if cli_agent and f"coder_{key}" in info:
        return info[f"coder_{key}"]
    return info.get(key)


class RefusalError(Exception):
    """The API refused the request itself (Anthropic stop_reason "refusal":
    no content, 0 output tokens, stop_details naming the policy). Not a
    transport error: the same request gets the same answer, so LLMManager
    skips its retries and falls back where it can instead of asking three
    times and reporting an empty response."""


def screenshots(shot) -> list:
    """The images a step's user message carries, in order. The step passes
    one base64 JPEG (the usual case on every platform) or a list of them: the
    earlier ones whose text is not written yet (image_to_text), the current one,
    then, from the browser agent, the screens a scrape read covered."""
    if not shot:
        return []
    if isinstance(shot, (list, tuple)):
        return [s for s in shot if s]
    return [shot]


_TLS_PROBED = set()
_TLS_LOCK = threading.Lock()
# The OS-store context once the probe put it in place (None until then).
# requests and httpx pick it up through the patches below; the Gemini SDK
# builds its own httpx client with an explicit verify, so google/service.py
# asks tls_verify() and hands it over itself.
_TLS_VERIFY = None


def tls_verify():
    """The SSL context the Windows probe switched the providers to, or None
    while certifi's own verification is in use (always, off Windows)."""
    return _TLS_VERIFY

# The host each provider's API calls go to (its service.py). The probe only
# ever contacts the provider being built; aws and Vertex are in _tls_probe_url.
_TLS_PROBE_URLS = {
    "openrouter": "https://openrouter.ai/",
    "groq": "https://api.groq.com/",
    "openai": "https://api.openai.com/",
    "anthropic": "https://api.anthropic.com/",
    "google": "https://generativelanguage.googleapis.com/",
    "perplexity": "https://api.perplexity.ai/",
    "together": "https://api.together.xyz/",
    "cerebras": "https://api.cerebras.ai/",
    "requesty": "https://router.requesty.ai/",
    "xindu": "https://xindu.xyz",
    "hcompany": "https://api.hcompany.ai/",
    "inco": "https://api.inco.ai/",
    "copilot": "https://api.githubcopilot.com/",
}


def _tls_probe_url(provider: str, model: str):
    """The API host `provider` calls for `model`; None for a provider not
    listed here, which is then not probed."""
    if provider == "google" and str(model).endswith("-vertex"):
        return "https://aiplatform.googleapis.com/"
    if provider == "aws":
        from .aws.view import DEFAULT_REGION
        region = (os.getenv("AWS_BEDROCK_REGION") or "").strip().lower() or DEFAULT_REGION
        return f"https://bedrock-runtime.{region}.amazonaws.com/"
    return _TLS_PROBE_URLS.get(provider)


def _is_tls_cert_error(exc: BaseException) -> bool:
    # Certificate failures only, not a bare "ssl:": every OpenSSL error reads
    # "[SSL: ...]", so a connection a firewall closed mid-handshake passed for
    # interception. One rule, shared with the Telegram bot (utils/tls.py).
    return is_cert_error(exc)


def _ensure_tls_works(provider: str, model: str = "") -> None:
    """If this machine runs HTTPS interception (antivirus / corporate proxy)
    with a certificate Python's certifi bundle can't validate — which breaks
    EVERY https call, including the LLM providers — make requests/httpx use
    the OS trust store (where the interceptor's root is usually installed;
    utils/tls.py). If that also fails, the build stops with TLSError, whose
    message says what to do. Verification is never turned off: a certificate
    error is exactly what an attacker in the middle of the connection
    produces, so it must never be the thing that weakens the connection.

    This used to probe with httpx against api.openai.com and treat "OS store
    works" as "we're done". That missed the actual failure: OpenRouter uses
    `requests`, which verifies against certifi, not the Windows store. Norton
    (and similar) intercept OpenRouter/OpenAI with a Shield root that Windows
    trusts and certifi does not — Google often still verifies, so a naive
    probe of an unrelated host looks healthy.

    So it probes the host the provider being built calls (_tls_probe_url),
    once per host. A fixed openrouter.ai probe contacted OpenRouter for every
    provider: Defender on a company laptop blocked it for a Gemini user, and
    the blocked handshake was read as interception.

    Secure by default: only acts on a genuine CERTIFICATE error, never on a
    plain network error, and a host it could not reach is probed again on
    the next build. Idempotent. Windows only: on macOS and Linux it returns
    at once, and they keep their default verification. Called by
    build_provider (llm_manager.py) before every provider is built, so it runs
    ahead of the first request from every manager, the browser agent's included.
    A manager built while another is probing waits for it: a provider's
    requests.Session takes the fix only if it is in place when the Session
    is made.
    """
    if sys.platform != "win32":
        return
    probe = _tls_probe_url(provider, model)
    if not probe:
        return
    with _TLS_LOCK:
        if probe not in _TLS_PROBED and _probe_tls(probe):
            _TLS_PROBED.add(probe)


def _probe_tls(probe: str) -> bool:
    """The probe itself; _ensure_tls_works runs it once per host. True once
    settled: certifi verifies the host, or the OS store does and is now in
    place. False when the host could not be reached (offline, a timeout):
    nothing changes, and the next build probes again. Raises TLSError when
    neither store verifies the host."""
    try:
        import requests
        from requests.adapters import HTTPAdapter
    except Exception:
        return True

    try:
        requests.get(probe, timeout=6)
        return True  # certifi already works → leave everything as-is
    except Exception as e:
        if not _is_tls_cert_error(e):
            return False  # network / other error → don't weaken a secure machine

    global _TLS_VERIFY
    os_ctx = os_context()
    _orig_pool = HTTPAdapter.init_poolmanager

    def _use_os_store(self, connections, maxsize, block=False, **pool_kwargs):
        pool_kwargs.setdefault("ssl_context", os_ctx)
        return _orig_pool(self, connections, maxsize, block=block, **pool_kwargs)

    HTTPAdapter.init_poolmanager = _use_os_store
    try:
        requests.get(probe, timeout=6)
    except Exception as e:
        HTTPAdapter.init_poolmanager = _orig_pool
        if not _is_tls_cert_error(e):
            return False  # the network went away between the two probes
        # The OS rejects the interceptor's certificate too. Stop here, with
        # the one message: never connect unverified.
        raise TLSError(tls_message(probe)) from None
    _TLS_VERIFY = os_ctx
    print("[tls] an antivirus or proxy re-signs HTTPS on this computer -- the "
          "AI providers' API calls verify against the Windows certificate "
          "store instead. Nothing to do; to go back to the default, turn off "
          "HTTPS/SSL scanning for those domains in the antivirus (e.g. "
          "Norton Web/Mail Shield).",
          file=sys.stderr, flush=True)
    try:
        import httpx
        _orig_client = httpx.Client.__init__

        def _client_init(self, *a, **kw):
            kw.setdefault("verify", os_ctx)
            _orig_client(self, *a, **kw)

        httpx.Client.__init__ = _client_init
        _orig_aclient = httpx.AsyncClient.__init__

        def _aclient_init(self, *a, **kw):
            kw.setdefault("verify", os_ctx)
            _orig_aclient(self, *a, **kw)

        httpx.AsyncClient.__init__ = _aclient_init
    except Exception:
        pass
    return True


# llm_manager and responses are Rust (llm_manager.rs and responses.rs, in
# place of llm_manager.py and responses.py), in the llm_provider part of the
# one Rust extension, AutoCua.agent_native (the crate is AutoCua/Cargo.toml,
# and AutoCua/utils/rust.py builds it). The providers beside them stay Python,
# except anthropic, aws, cerebras, copilot, google, groq, hcompany, inco, ollama, openai,
# openrouter, perplexity, requesty, together and xindu, whose own __init__.py files load their
# Rust (view.rs, service.rs).
#
# This block is their loader, like AutoCua/vault/__init__.py, and sits at the
# end of this file because llm_manager imports _ensure_tls_works and
# RefusalError from it, and responses LLM_HTTP_TIMEOUT, http_timeout, out_cap
# and screenshots. Each Rust module is put in sys.modules under its old
# dotted name, AutoCua.llm_provider.llm_manager and
# AutoCua.llm_provider.responses, so every import of those names keeps
# working unchanged (the tool registries, the Ollama provider and the Rust
# agents; the OpenRouter, OpenAI and Perplexity providers). What each .py did
# when it was imported is done here, in the same order: its import lines bind
# their names on the module, then the Rust runs the rest of its lines
# (llm_manager's provider table, load_dotenv(), the constants, the functions
# and the class; responses' constants and functions). Loading the extension
# imports none of them.

from AutoCua.utils.rust import ensure_built as _ensure_built  # noqa: E402

# A checkout builds or refreshes the extension with cargo. A pip wheel ships
# it prebuilt (no Cargo.toml in it), so cargo is never touched from a wheel.
_ensure_built()

try:
    from AutoCua.agent_native import llm_provider as _native  # noqa: E402
    _llm_manager = _native.llm_manager
    _responses = _native.responses
except (ImportError, AttributeError) as _error:
    if "AutoCua.agent_native" not in sys.modules:
        raise
    # The extension is loaded but has no llm_provider part: it was built
    # before this code. An app that was open during an update keeps the one
    # it loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: it has no "
        "'llm_provider' part (the LLM manager every agent sends its requests "
        "through). Close every AutoCua window and start again.") from _error


def _bind_llm_manager():
    """What llm_manager.py's lines did: its import lines bound on the module,
    then everything it made, made by the Rust in the same order. load_dotenv()
    finds its .env from this file, in the folder llm_manager.py was in."""
    import copy
    import importlib
    import os
    import sys
    import time
    from typing import Optional

    from dotenv import load_dotenv

    from . import _ensure_tls_works, RefusalError
    for name, value in list(locals().items()):
        setattr(_llm_manager, name, value)
    _llm_manager._build()
    del _llm_manager._build


# As the import system did: a name already in sys.modules (a reload of this
# package) is left as it is, and a failure leaves it out.
if _llm_manager.__name__ not in sys.modules:
    sys.modules[_llm_manager.__name__] = _llm_manager
    try:
        _bind_llm_manager()
    except BaseException:
        sys.modules.pop(_llm_manager.__name__, None)
        raise
    llm_manager = _llm_manager


def _bind_responses():
    """What responses.py's lines did: its import lines bound on the module,
    then everything it made, made by the Rust in the same order."""
    import json
    from typing import Optional

    import requests

    from . import LLM_HTTP_TIMEOUT, http_timeout, out_cap, screenshots
    for name, value in list(locals().items()):
        setattr(_responses, name, value)
    _responses._build()
    del _responses._build


# The same for responses.
if _responses.__name__ not in sys.modules:
    sys.modules[_responses.__name__] = _responses
    try:
        _bind_responses()
    except BaseException:
        sys.modules.pop(_responses.__name__, None)
        raise
    responses = _responses
del _bind_llm_manager, _llm_manager, _bind_responses, _responses, _native, _ensure_built
