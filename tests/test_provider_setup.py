"""Exercise the public provider builder without any external requests."""

import os
import unittest
from unittest.mock import Mock, patch

from AutoCua.llm_provider import llm_manager


class ProviderSetupTest(unittest.TestCase):
    def test_missing_key_does_not_probe(self):
        with (
            patch.dict(os.environ, {}, clear=True),
            patch("AutoCua.read_env", return_value={}),
            patch.object(llm_manager, "_ensure_tls_works") as probe,
        ):
            for provider in ("openai", "requesty", "groq", "inco", "xindu"):
                with self.subTest(provider=provider):
                    with self.assertRaisesRegex(ValueError, "API key not provided"):
                        llm_manager.build_provider(provider, "model", {})
                    probe.assert_not_called()

    def test_configured_provider_probes_before_session_creation(self):
        for name in ("requesty", "inco"):
            calls = Mock()
            with (
                self.subTest(provider=name),
                patch.object(llm_manager, "_ensure_tls_works", calls.probe),
                patch("requests.Session", calls.session),
            ):
                provider = llm_manager.build_provider(name, "model", {}, api_key="test")
                self.assertEqual(provider.api_key, "test")
                self.assertEqual([c[0] for c in calls.mock_calls], ["probe", "session"])
                calls.probe.assert_called_once_with(name, "model")

    def test_windows_probe_stops_before_construction_on_failure(self):
        from AutoCua import llm_provider

        with (
            patch.object(llm_provider, "sys", platform="win32"),
            patch.object(llm_provider, "_TLS_PROBED", set()),
            patch.object(
                llm_provider,
                "_probe_tls",
                side_effect=llm_provider.TLSError("untrusted"),
            ) as probe,
            patch.object(llm_manager, "_provider_class") as provider_class,
            patch.dict(os.environ, {}, clear=True),
            patch("AutoCua.read_env", return_value={}),
        ):
            with self.assertRaisesRegex(ValueError, "API key not provided"):
                llm_manager.build_provider("requesty", "model", {})
            probe.assert_not_called()
            with self.assertRaises(llm_provider.TLSError):
                llm_manager.build_provider("requesty", "model", {}, api_key="test")
            probe.assert_called_once_with("https://router.requesty.ai/")
            provider_class.assert_not_called()

    def test_child_agents_keep_the_selected_provider_key_name(self):
        from AutoCua.universal_tool.browser_agent.service import _PROVIDER_ENV_KEY

        self.assertEqual(_PROVIDER_ENV_KEY["xindu"], "XINDU_API_KEY")
        self.assertEqual(_PROVIDER_ENV_KEY["copilot"], "COPILOT_GITHUB_TOKEN")
        self.assertEqual(_PROVIDER_ENV_KEY.keys(), llm_manager._PROVIDER_CLASSES.keys())

    def test_keyless_providers_still_probe_before_setup(self):
        with (
            patch.dict(os.environ, {}, clear=True),
            patch("AutoCua.read_env", return_value={}),
            patch.object(llm_manager, "_ensure_tls_works") as probe,
            patch.object(llm_manager, "_provider_class") as provider_class,
            patch.object(llm_manager, "_model_info_getter") as lookup,
        ):
            lookup.return_value.return_value = {"vertex": True}
            for provider, model in (
                ("google", "model-vertex"),
                ("ollama", "local"),
                ("copilot", "model"),
            ):
                with self.subTest(provider=provider):
                    built = llm_manager.build_provider(provider, model, {})
                    self.assertIs(built, provider_class.return_value.return_value)
                    probe.assert_called_with(provider, model)

    def test_whitespace_credentials_do_not_probe_or_create_a_session(self):
        blank = " \t "
        saved = {"XINDU_API_KEY": blank}
        for source, explicit, env, settings in (
            ("runtime", blank, {}, {}),
            ("environment", None, saved, {}),
            ("settings", None, {}, saved),
        ):
            with (
                self.subTest(source=source),
                patch.dict(os.environ, env, clear=True),
                patch("AutoCua.read_env", return_value=settings),
                patch.object(llm_manager, "_ensure_tls_works") as probe,
                patch("requests.Session") as session,
            ):
                with self.assertRaisesRegex(ValueError, "Xindu API key not provided"):
                    llm_manager.build_provider(
                        "xindu", "gpt-6.3-astra", {}, api_key=explicit
                    )
                probe.assert_not_called()
                session.assert_not_called()
