# SPDX-License-Identifier: GPL-3.0-only
"""Regression test reproducing Qt 6.10 moc 'No relevant classes found' failure."""

import pathlib
import unittest


def moc_brace_depth(src: str) -> int:
    """Count unmatched '{' using Qt 6.10 moc's tokenizer (no C++11 R"(...)" support)."""
    i, n, depth = 0, len(src), 0
    while i < n:
        ch = src[i]
        if ch == '"':
            i += 1
            while i < n and src[i] != '"':
                i += 2 if src[i] == "\\" else 1
            i += 1
        elif src.startswith("//", i):
            nl = src.find("\n", i)
            i = n if nl == -1 else nl + 1
        elif src.startswith("/*", i):
            end = src.find("*/", i + 2)
            i = n if end == -1 else end + 2
        else:
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            i += 1
    return depth


class MocLexerCompatTest(unittest.TestCase):
    def test_qt_moc_sources_close_all_braces(self) -> None:
        tests_dir = pathlib.Path(__file__).resolve().parent
        for path in sorted(tests_dir.glob("*_test.cpp")):
            text = path.read_text(encoding="utf-8")
            if "Q_OBJECT" in text and '.moc"' in text:
                with self.subTest(file=path.name):
                    self.assertEqual(
                        moc_brace_depth(text),
                        0,
                        f"{path.name}: unbalanced braces under Qt moc lexer (causes 'No relevant classes found')",
                    )


if __name__ == "__main__":
    unittest.main()
