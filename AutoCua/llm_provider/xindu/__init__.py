"""Expose the native provider through the manager's standard import paths."""

import sys

from AutoCua.agent_native.llm_provider.xindu import service, view

sys.modules[service.__name__] = service
sys.modules[view.__name__] = view
XinduProvider = service.XinduProvider
MODEL_MAPPINGS = view.MODEL_MAPPINGS
get_model_info = view.get_model_info

__all__ = ["MODEL_MAPPINGS", "XinduProvider", "get_model_info"]
