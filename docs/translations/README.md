# Translating Nyra

`nyra-strings-en.json` has every text Nyra shows: 620 lines of `"key": "English text"`.
A translation is the same file with every **value** translated, saved as
`nyra-strings-<code>.json` (`fr`, `es`, `de`, `tr`, `pt-BR`, `it`, `id`, `ms`, …). Give the
finished files to the agent, which checks them and builds them into the app.

Regenerate the English file after strings change: `python3 scripts/i18n/export.py`.

## Prompt to give the translator (Gemini or a person)

Attach `nyra-strings-en.json` and paste this, with the language filled in:

---

Translate the attached JSON file into **[LANGUAGE]** for Nyra, a desktop app for photos, videos
and music (Windows, macOS, Linux). Return the complete JSON file only, valid JSON, with exactly
the same 620 keys in the same order. Translate the values; never change a key.

Rules:

1. **Tone:** plain, short and friendly, the way Windows and macOS themselves word their menus
   and settings in [LANGUAGE] (use the same formal or informal "you" they use). Buttons and menu
   items stay short: a label that is two words in English should not become a sentence.
2. **`{}` is a slot** the app fills with a number or a name. Keep every `{}`, the same count, in
   the same order. Example: `"{} h {} min"` is hours then minutes.
3. **Never translate:** `Nyra`, `GitHub`, `GPL-3.0`, key names (`Ctrl`, `Shift`, `Alt`, `Esc`,
   `Enter`, `Del`, `F2`, `F5`, …), file formats (`JPEG`, `PNG`, `MP3`, `HEIC`, `RAW`, …), and the
   search words `year:` and `is:` with what follows them (`year:2024  or  year:2020..2023` keeps
   `year:` and the numbers; only `or` is translated).
4. **Keys starting with `kw_`** are hidden search words for Settings search, separated by spaces.
   Write the [LANGUAGE] words people would type, then keep the English words after them.
5. **`v_months`** is exactly 12 short month names separated by single spaces (Jan … Dec). Keep it
   12 words with no spaces inside a name.
6. Keep the punctuation the English uses where it makes sense in [LANGUAGE]: `…` at the end of a
   menu item that opens a dialog, `·` between parts, `‘ ’` quotes (or [LANGUAGE]'s own quotes).
7. Theme names (Sapphire, Daylight, Titanium, Amethyst, Emerald, Rose quartz, Graphite,
   Sandstone, OLED) may be translated if [LANGUAGE] users would expect it; keep them short.

---

## What the agent checks when a file comes back

Same keys, nothing missing, valid JSON; the same number of `{}` per value; `v_months` has 12
words; `Nyra` and key names are unchanged; the font draws every letter; long labels are checked
in the app at the narrowest window, in every theme.
