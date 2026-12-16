# 2026-12-16: eight Latin-script UI languages

Owner's hand translations (`docs/translations/nyra-strings-{de,es,fr,id,it,ms,pt-BR,tr}.json`) are now
built in. Languages: Deutsch, Español, Français, Bahasa Indonesia, Italiano, Bahasa Melayu,
Português (Brasil), Türkçe, next to English and العربية.

## Acceptance criteria
- AC-LL-1 every table equals its JSON; each language is listed under its own name.
- AC-LL-2 `{}` counts equal English per key; `v_months` has 12 words.
- AC-LL-3 no table says "Lucidra" (the existing `ac_rename_a_1` runs over every table).
- AC-LL-4 every character of every table is in the bundled fonts (`ac_ll_4_*`).
- AC-LL-5 the setting round-trips through the file as a stable code; an unknown code gives English.
- AC-LL-6 goldens: Settings > General and Music with filters, German and French, Daylight + Sapphire LTR.
- AC-LL-7 golden: the language dropdown open (Daylight LTR, Sapphire RTL).

## What changed
- `scripts/i18n/import.py <code>` writes `crates/lucidra-app/src/i18n/<code>.rs` from the JSON and refuses
  bad files. The `.rs` tables are generated: edit the JSON, run the script.
- `i18n/mod.rs`: 10 languages in `LANGUAGES`; `Lang::of` compares the part before `-`/`_` (so `pt_PT` gives the
  Brazilian table). Stored codes: en, ar, de, es, fr, id, it, ms, pt-BR, tr.
- The language row moved from Appearance to Settings > General as the kit's dropdown (owner decision).
- First start stays English: nothing in the app reads the OS language today, so none was added
  (it would need an OS locale call; decide with the owner).
- Fonts: Inter lacked ğ İ ı œ Ş ş. `scripts/fonts/subset_inter.py` rebuilds Inter.ttf from upstream
  InterVariable 4.0 with Latin Extended-A added: 79,836 to 83,564 bytes (+3.7 KB).
- `lang_english` / `lang_arabic` are no longer read (the dropdown shows own names only). They stay in
  the tables and JSON; `every_string_is_used` skips them (`ponytail:`). Delete them with the owner's OK.

## Too long / clipped
- Settings search field placeholder is cut mid-word with no ellipsis: de "Einstellungen durc|", fr
  "Rechercher dans l|". Layout of the field, not the translation.
- At the narrowest window (720x480) every `setting_row` shows only its control, in English too (separate bug).
