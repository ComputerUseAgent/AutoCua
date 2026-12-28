# AutoCua/llm_provider/inco/__init__.py
#
# The Inco provider (https://api.inco.ai/v1) is Rust (view.rs and service.rs),
# in the llm_provider part of the one Rust extension, AutoCua.agent_native
# (the crate is AutoCua/Cargo.toml, and AutoCua/utils/rust.py builds it). The
# models' table, MODEL_MAPPINGS, is at the top of view.rs: one block per model.
#
# This __init__ is its loader: it puts the two Rust modules in sys.modules
# under their dotted names, AutoCua.llm_provider.inco.view and
# AutoCua.llm_provider.inco.service, which is how the LLM manager and the
# app's model list import a provider.

import sys as _sys

try:
    # The extension is already loaded and fresh: llm_provider/__init__.py
    # built and imported it before this package.
    from AutoCua.agent_native import llm_provider as _native
    view, service = _native.inco.view, _native.inco.service
except (ImportError, AttributeError) as _error:
    if "AutoCua.agent_native" not in _sys.modules:
        raise
    # The extension is loaded but has no llm_provider.inco part: it was built
    # before this code. An app that was open during an update keeps the one
    # it loaded when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: it has no "
        "'llm_provider.inco' part (the Inco models and the provider that sends "
        "their requests). Close every AutoCua window and start again.") from _error

for _module in (view, service):
    _sys.modules[_module.__name__] = _module
del _module, _native, _sys

from .service import IncoProvider  # noqa: E402
from .view import MODEL_MAPPINGS, get_model_info  # noqa: E402

__all__ = ['IncoProvider', 'MODEL_MAPPINGS', 'get_model_info']
