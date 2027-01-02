"""Offline tests for the compiled web tool. Run from the repository root:
python -m unittest discover -s AutoCua/llm_provider/custom_search_provider
"""

import json
import os
import unittest
from contextlib import ExitStack
from unittest.mock import Mock, patch

import AutoCua
from AutoCua.universal_tool.web import WebService, search_services


class ContextDevSearch(unittest.TestCase):
    def setUp(self):
        self.saved = {"CONTEXT_DEV_API_KEY": "saved-test-key"}
        stack = ExitStack()
        self.addCleanup(stack.close)
        stack.enter_context(patch.dict(os.environ, {s["key"]: "" for s in search_services()}))
        stack.enter_context(patch("dotenv.load_dotenv"))
        stack.enter_context(patch.object(AutoCua, "read_env", self.saved.copy))
        # A missing key must not launch a browser during these tests.
        stack.enter_context(patch.object(AutoCua, "IS_COMPILED", True))
        self.get = stack.enter_context(patch("requests.get"))
        self.post = stack.enter_context(patch("requests.post"))
        self.sleep = stack.enter_context(patch("time.sleep"))
        self.web = WebService("ollama", "local")

    def test_settings_and_priority(self):
        row = next(s for s in search_services() if s["id"] == "contextdev")
        self.assertEqual(row["name"], "Context.dev")
        self.assertEqual(row["key"], "CONTEXT_DEV_API_KEY")
        self.saved.clear()
        os.environ[row["key"]] = "  "
        self.assertIn("unavailable in the packaged build", self.web.search("docs"))
        self.get.assert_not_called()
        self.post.assert_not_called()

        self.saved.update({row["key"]: "saved-test-key", "SOFYA_API_KEY": "previous"})
        os.environ[row["key"]] = "test-key"
        self.post.return_value = Mock(status_code=200, text='{"results":[]}')
        self.web.search("docs")
        self.assertEqual(self.post.call_args.args[0], "https://sofya.co/v1/search")

    def test_request_and_sources(self):
        result = {"url": "https://example.org/guide", "title": "Guide",
                  "description": "First\nstep", "published_at": "2026-01-02"}
        self.post.return_value = Mock(status_code=200, text=json.dumps({"results": [result]}))
        answer = self.web.search("  " + "文" * 501)
        self.post.assert_called_once()
        args, kwargs = self.post.call_args
        self.assertEqual(args, ("https://api.context.dev/v1/search",))
        self.assertEqual(kwargs["headers"]["Authorization"], "Bearer saved-test-key")
        self.assertFalse(kwargs["allow_redirects"])
        self.assertEqual(kwargs["json"], {"query": "文" * 500, "index": {"id": "web"}, "limit": 10})
        self.assertIn("[Guide](https://example.org/guide) (published 2026-01-02)\n  First step", answer)

    def test_empty_and_failed_responses(self):
        os.environ["CONTEXT_DEV_API_KEY"] = "test-key"
        for status, body, expected in (
            (200, '{"results":[]}', "No web results found."),
            (200, "{}", "status: error"),
            (200, '{"results":[],"error":"failed"}', "status: error"),
            (200, "invalid", "status: error"),
            (307, "", "HTTP 307"),
            (429, '{"message":"private response"}', "HTTP 429"),
        ):
            with self.subTest(status=status, body=body):
                self.post.reset_mock()
                self.post.return_value = Mock(status_code=status, text=body)
                answer = self.web.search("docs")
                self.assertIn(expected, answer)
                self.assertNotIn("test-key", answer)
                self.assertNotIn("private response", answer)
                self.assertNotIn("3 attempts", answer)
                self.post.assert_called_once()
                self.assertEqual(self.post.call_args.kwargs["headers"]["Authorization"], "Bearer test-key")
        self.sleep.assert_not_called()
        self.get.assert_not_called()

    def test_timeout_does_not_retry_or_show_key(self):
        self.post.side_effect = TimeoutError("saved-test-key")
        answer = self.web.search("docs")
        self.assertIn("status: error", answer)
        self.assertNotIn("saved-test-key", answer)
        self.post.assert_called_once()
        self.sleep.assert_not_called()
