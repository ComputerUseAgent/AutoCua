# AutoCua/llm_provider/google/__init__.py
#
# The Google provider (Gemini, through AI Studio or Vertex AI) is Rust
# (view.rs and service.rs, in place of view.py and service.py), in the
# llm_provider part of the one Rust extension, AutoCua.agent_native (the
# crate is AutoCua/Cargo.toml, and AutoCua/utils/rust.py builds it). The
# models' table, MODEL_MAPPINGS, is at the top of view.rs: one block per
# model.
#
# This __init__ is its loader, like AutoCua/vault/__init__.py. Each Rust
# module is put in sys.modules under its old dotted name,
# AutoCua.llm_provider.google.view and AutoCua.llm_provider.google.service,
# so every import of those names keeps working unchanged (the LLM manager,
# the app's model list). What each .py did when it was imported is done
# here, in the order the old imports ran it (service.py's view import line
# imported view.py): view's import line binds its name on the module and the
# Rust runs the rest of view.py's lines (the table and the functions); then
# service's import lines bind their names and the Rust runs the rest of
# service.py's lines (load_dotenv(), the functions and the class).
# load_dotenv() finds its .env from this file, in the folder service.py was
# in. Loading the extension imports none of them.

import sys as _sys

try:
    # The extension is already loaded and fresh: llm_provider/__init__.py
    # built and imported it before this package.
    from AutoCua.agent_native import llm_provider as _native  # noqa: E402
    _view = _native.google.view
    _service = _native.google.service
except (ImportError, AttributeError) as _error:
    if "AutoCua.agent_native" not in _sys.modules:
        raise
    # The extension is loaded but has no llm_provider.google part: it was
    # built before this code. An app that was open during an update keeps the
    # one it loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: it has no "
        "'llm_provider.google' part (the Gemini models and the provider that "
        "sends their requests). Close every AutoCua window and start "
        "again.") from _error


def _bind_view():
    """What view.py's lines did: its import line bound on the module, then
    everything it made, made by the Rust in the same order."""
    from .. import entry_value
    for name, value in list(locals().items()):
        setattr(_view, name, value)
    _view._build()
    del _view._build


# As the import system did: a name already in sys.modules (a reload of this
# package) is left as it is, and a failure leaves it out.
if _view.__name__ not in _sys.modules:
    _sys.modules[_view.__name__] = _view
    try:
        _bind_view()
    except BaseException:
        _sys.modules.pop(_view.__name__, None)
        raise
    view = _view


def _bind_service():
    """What service.py's lines did: its import lines bound on the module,
    then everything it made, made by the Rust in the same order."""
    import os
    import base64
    import json
    from typing import Dict, Any, Optional

    from google import genai
    from google.genai import types
    from dotenv import load_dotenv

    from .view import get_model_info, get_thinking_level, MODEL_MAPPINGS
    from .. import http_timeout, out_cap, screenshots, tls_verify
    for name, value in list(locals().items()):
        setattr(_service, name, value)
    _service._build()
    del _service._build


# The same for service.
if _service.__name__ not in _sys.modules:
    _sys.modules[_service.__name__] = _service
    try:
        _bind_service()
    except BaseException:
        _sys.modules.pop(_service.__name__, None)
        raise
    service = _service


def _build_sdk_models_without_caller_frames():
    """Let the SDK's models be built on a thread that Rust started.

    google-genai builds each of its pydantic models on first use
    (defer_build), and pydantic's model_rebuild looks up its CALLER's frame
    for names the annotations may use: sys._getframe(n). The Rust parts call
    the SDK from threads Rust started (the browser agent sends its requests
    from one: browser/tool_registry/service.rs send_py), with no Python frame
    under the call. There the first types.Content, ThinkingConfig or
    GenerateContentConfig of the process raised "ValueError: call stack is
    not deep enough", and every Gemini request of an extension task failed
    with it. The SDK's models only name types of their own module, so on
    that error the model is built without the caller's frame (depth 0, as
    pydantic builds a model made at module level)."""
    try:
        from google.genai import _common
    except ImportError:
        return
    sdk_rebuild = _common.BaseModel.model_rebuild.__func__
    if getattr(sdk_rebuild, "_without_caller_frames", False):
        return      # already in place (a reload of this package)

    def model_rebuild(cls, *, force=False, raise_errors=True,
                      _parent_namespace_depth=2, _types_namespace=None):
        # One frame more than the caller counted: this one, in between.
        depth = _parent_namespace_depth + 1 if _parent_namespace_depth > 0 else 0
        try:
            return sdk_rebuild(cls, force=force, raise_errors=raise_errors,
                               _parent_namespace_depth=depth,
                               _types_namespace=_types_namespace)
        except ValueError as error:
            if depth == 0 or "call stack is not deep enough" not in str(error):
                raise
            return sdk_rebuild(cls, force=force, raise_errors=raise_errors,
                               _parent_namespace_depth=0,
                               _types_namespace=_types_namespace)

    model_rebuild._without_caller_frames = True
    _common.BaseModel.model_rebuild = classmethod(model_rebuild)


_build_sdk_models_without_caller_frames()
del _bind_view, _view, _bind_service, _service, _native, _sys, _build_sdk_models_without_caller_frames

from .service import GoogleProvider  # noqa: E402
from .view import MODEL_MAPPINGS, get_model_info  # noqa: E402

__all__ = ['GoogleProvider', 'MODEL_MAPPINGS', 'get_model_info']
