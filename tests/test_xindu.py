"""Offline calls through the same LLMManager and HTTP boundary used by the app."""

import json
import os
import unittest
from unittest.mock import patch

from requests import Response

from AutoCua.llm_provider import llm_manager


class TextTools(llm_manager.LLMManager):
    MAIN_TOOLS = (
        {"name": "label", "parameters": {"type": "object", "properties": {}}},
    )
    MAIN_TOOLS_CLAUDE = MAIN_TOOLS


def reply(body):
    response = Response()
    response.status_code = 200
    response._content = json.dumps(body).encode()
    return response


class XinduTest(unittest.TestCase):
    def setUp(self):
        probe = patch.object(llm_manager, "_ensure_tls_works")
        self.probe = probe.start()
        self.addCleanup(probe.stop)

    def test_separate_credentials(self):
        with (
            patch.dict(os.environ, {"OPENAI_API_KEY": "other"}, clear=True),
            patch("AutoCua.read_env", return_value={}),
            patch("requests.Session.request") as request,
        ):
            with self.assertRaisesRegex(ValueError, "Xindu API key"):
                TextTools("xindu", "gpt-6.3-astra", mode="text")
            self.probe.assert_not_called()
            request.assert_not_called()

    @patch("requests.Session.post")
    def test_astra_uses_responses_with_tools(self, post):
        post.return_value = reply(
            {
                "status": "completed",
                "output": [
                    {
                        "type": "function_call",
                        "call_id": "label_1",
                        "name": "label",
                        "arguments": '{"text":"ok"}',
                        "async": True,
                    }
                ],
                "usage": {"input_tokens": 12, "output_tokens": 3},
            }
        )
        manager = TextTools("xindu", "gpt-6.3-astra", api_key="test")
        result = manager.send_request(
            [{"role": "user", "content": "Label this"}], "YWJj"
        )
        self.assertEqual(
            result["tool_calls"],
            [{"id": "label_1", "name": "label", "arguments": {"text": "ok"}}],
        )
        self.assertEqual(manager.last_usage["input_tokens"], 12)
        self.assertEqual(post.call_args.args, ("https://xindu.xyz/v1/responses",))
        self.assertEqual(
            post.call_args.kwargs["headers"]["Authorization"], "Bearer test"
        )
        data = post.call_args.kwargs["json"]
        self.assertEqual(data["model"], "gpt-6.3-astra")
        self.assertEqual(data["tools"][0]["name"], "label")
        self.assertEqual(data["input"][0]["content"][0]["text"], "Label this")
        self.assertNotIn("messages", data)
        self.assertEqual(
            data["input"][0]["content"][1],
            {"type": "input_image", "image_url": "data:image/jpeg;base64,YWJj"},
        )

    @patch("requests.Session.post")
    def test_text_mode_uses_chat_with_its_own_env_key(self, post):
        post.return_value = reply({"choices": [{"message": {"content": "ok"}}]})
        with patch.dict(
            os.environ, {"XINDU_API_KEY": "own", "OPENAI_API_KEY": "other"}
        ):
            manager = TextTools("xindu", "gpt-6.3-astra", mode="text")
        self.assertEqual(
            manager.send_request([{"role": "user", "content": "Hi"}]), "ok"
        )
        self.assertEqual(
            post.call_args.args, ("https://xindu.xyz/v1/chat/completions",)
        )
        self.assertEqual(
            post.call_args.kwargs["headers"]["Authorization"], "Bearer own"
        )
        self.assertNotIn("tools", post.call_args.kwargs["json"])

    @patch("requests.Session.post")
    def test_chat_tools_keep_model_and_call_id(self, post):
        post.return_value = reply(
            {
                "choices": [
                    {
                        "message": {
                            "tool_calls": [
                                {
                                    "id": "label_2",
                                    "function": {"name": "label", "arguments": "{}"},
                                }
                            ]
                        }
                    }
                ]
            }
        )
        for model in (
            "claude-opus-5-6",
            "gemini-4-argon",
            "gemini-4-neon",
            "gemini-4-carbon",
            "gemini-4-hydrogen",
        ):
            with self.subTest(model=model):
                manager = TextTools("xindu", model, api_key="test")
                original = [{"role": "user", "content": "Label"}]
                result = manager.send_request(original, "YWJj")
                sent = post.call_args.kwargs["json"]["messages"][0]["content"]
                if model == "gemini-4-argon":
                    self.assertEqual(
                        sent[1]["image_url"]["url"], "data:image/jpeg;base64,YWJj"
                    )
                else:
                    self.assertEqual(sent, "Label")
                self.assertEqual(original[0]["content"], "Label")
                self.assertEqual(result["tool_calls"][0]["id"], "label_2")
                self.assertEqual(
                    post.call_args.args, ("https://xindu.xyz/v1/chat/completions",)
                )
                self.assertEqual(post.call_args.kwargs["json"]["model"], model)

    def test_model_picker_uses_static_entries(self):
        with patch("requests.Session.request") as request:
            from AutoCua.llm_provider.xindu.view import MODEL_MAPPINGS

            self.assertEqual(len(MODEL_MAPPINGS), 6)
            self.assertEqual(
                {key for key, entry in MODEL_MAPPINGS.items() if entry["vision"]},
                {"gpt-6.3-astra", "gemini-4-argon"},
            )
            for name in MODEL_MAPPINGS:
                self.assertEqual(
                    llm_manager.resolve_model_info("xindu", name)["api_name"], name
                )
            self.probe.assert_not_called()
            request.assert_not_called()

    @patch("requests.Session.post")
    def test_manager_can_hide_and_restore_notes(self, post):
        class ToolsWithNotes(TextTools):
            MAIN_TOOLS = TextTools.MAIN_TOOLS + (
                {
                    "name": "reasoning",
                    "parameters": {"type": "object", "properties": {}},
                },
            )

        post.return_value = reply({"choices": [{"message": {"content": "ok"}}]})
        manager = ToolsWithNotes("xindu", "gemini-4-argon", api_key="test")
        for show, expected in ((False, ["label"]), (True, ["label", "reasoning"])):
            manager.show_notes_tool(show)
            manager.send_request([{"role": "user", "content": "Label"}])
            tools = post.call_args.kwargs["json"]["tools"]
            self.assertEqual([tool["function"]["name"] for tool in tools], expected)
