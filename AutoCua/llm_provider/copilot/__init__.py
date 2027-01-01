# AutoCua/llm_provider/copilot/__init__.py
#
# The GitHub Copilot provider is Rust, in the llm_provider part of the one
# Rust extension, AutoCua.agent_native: view.rs has the models' table,
# available.rs asks GitHub's own `copilot` program which of them this person
# has, and service.rs asks it for Copilot's address and sends the requests
# there (its first lines say how).
#
# This __init__ is its loader: it puts the two modules in sys.modules under
# their dotted names, AutoCua.llm_provider.copilot.view and
# AutoCua.llm_provider.copilot.service, where the LLM manager looks for them.

import sys as _sys

try:
    # The extension is already loaded and fresh: llm_provider/__init__.py
    # built and imported it before this package.
    from AutoCua.agent_native import llm_provider as _native
    view = _native.copilot.view
    service = _native.copilot.service
except (ImportError, AttributeError) as _error:
    if "AutoCua.agent_native" not in _sys.modules:
        raise
    # An app that was open during an update keeps the extension it loaded
    # when it started.
    raise ImportError(
        "AutoCua/agent_native is an older build than this code: it has no "
        "'llm_provider.copilot' part (the GitHub Copilot models and the "
        "provider that sends their requests). Close every AutoCua window and "
        "start again.") from _error

_sys.modules[view.__name__] = view
_sys.modules[service.__name__] = service
del _native, _sys

from .service import CopilotProvider  # noqa: E402
from .view import MODEL_MAPPINGS, get_model_info  # noqa: E402

__all__ = ['CopilotProvider', 'MODEL_MAPPINGS', 'get_model_info']
