"""محرّك ملفات الأوامر المرنة (بأسلوب تالون — `~/.talon/user/*.talon`).

يقرأ كل ملفات `*.mumli` و`*.talon` من مجلد `commands/` بجانب البرنامج، ويعيد
تحميلها **تلقائيًا فور تعديل أي ملف** بدون إعادة تشغيل البرنامج.

مثال ملف `commands/browser.mumli`:
```
app: chrome, edge, firefox
mode: command, dictate
---
احفظ الصفحة: @ctrl+s
دور في يوتيوب عن {text}: url:https://www.youtube.com/results?search_query={text_url}
ترجم {text}: url:https://translate.google.com/?sl=auto&tl=ar&text={text_url}
ملاحظة {text}: @enter, - {date} {time}: {text}
```

الأولوية عند المطابقة:
1. القواعد المخصّصة لبرنامج/عنوان (`app:` أو `title:`) قبل القواعد العامة.
2. القواعد التامة قبل قواعد الالتقاط المتغيّر (`{text}` / `<text>`).
3. الأمان: `url:` يقبل `http://` و`https://` فقط، و`app:` يعمل بلا `shell`.
"""

from __future__ import annotations

import re
import urllib.parse
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from app.commands import normalize
from app.system_actions import expand_placeholders

RULE_EXTENSIONS = (".mumli", ".talon")
LIST_EXTENSIONS = (".list", ".talon-list")
_CAPTURE_RE = re.compile(r"\{text\}|<text>", re.IGNORECASE)
_ALT_RE = re.compile(r"\(([^()]+)\)")
_LIST_PH_RE = re.compile(r"\{([a-zA-Z0-9_]+)\}")
_RESERVED_VARS = frozenset(
    {
        "text",
        "text_url",
        "date",
        "time",
        "datetime",
        "year",
        "month",
        "day",
        "weekday",
        "clipboard",
    }
)

EXAMPLE_FILE_CONTENT = """# مثال ملف أوامر مرنة لمُملي (احفظ الملف ويعمل فورًا بدون إعادة تشغيل)
# السطور قبل --- تحدّد متى يعمل الملف (اختيارية):
#   app: chrome, edge, firefox
#   title: youtube
#   mode: command, dictate
#   lang: ar, en
# المميزات المدعومة:
#   {text} / {text_url}  ← التقاط أي كلام (وعنوان مشفّر للروابط)
#   (افتح|شغل)           ← بدائل اختيارية لنفس الأمر
#   {sites}              ← قائمة ديناميكية من ملف sites.list
#   {date} · {time} · {datetime} · {clipboard}
#
# أمثلة جاهزة (أزل علامة # لتفعيل أي أمر):
# ---
# (افتح|شغل) {sites}: url:{sites}
# دور في يوتيوب عن {text}: url:https://www.youtube.com/results?search_query={text_url}
# ترجم {text}: url:https://translate.google.com/?sl=auto&tl=ar&text={text_url}
# توقيعي: تحياتي، أحمد — {date}
# احفظ واقفل: @ctrl+s, @ctrl+w
"""

EXAMPLE_LIST_CONTENT = """# قائمة مواقع ديناميكية — استخدمها في أي ملف أوامر عبر {sites}
# الصيغة: الاسم المنطوق: القيمة
# أزل علامة # لتفعيل أي موقع:
# يوتيوب: https://www.youtube.com
# جوجل: https://www.google.com
# جيميل: https://mail.google.com
# واتساب: https://web.whatsapp.com
"""


@dataclass(frozen=True)
class TalonRule:
    """قاعدة أمر واحدة محلَّلة من ملف خارجي."""

    source: str
    phrase_raw: str
    phrase_norm: str
    actions: tuple[str, ...]
    apps: tuple[str, ...] = ()
    titles: tuple[str, ...] = ()
    modes: tuple[str, ...] = ()
    langs: tuple[str, ...] = ()
    # إن احتوت القاعدة على `{text}`/`<text>`: (البادئة المُطبَّعة, اللاحقة المُطبَّعة)
    capture_prefix: str | None = None
    capture_suffix: str = ""
    # اسم قائمة ديناميكية (`sites` من `sites.list`) إن وُجدت داخل العبارة
    list_name: str | None = None
    specificity: int = field(init=False)

    def __post_init__(self) -> None:
        score = 0
        if self.apps or self.titles:
            score += 4
        if self.modes or self.langs:
            score += 2
        if self.capture_prefix is None:
            score += 1  # مطابقة تامة أدقّ من التقاط متغيّر
        object.__setattr__(self, "specificity", score)

    def matches_context(
        self, window_title: str = "", mode: str = "", lang: str = ""
    ) -> bool:
        t = (window_title or "").lower()
        if self.apps and (not t or not any(a in t for a in self.apps)):
            return False
        if self.titles and (not t or not any(s in t for s in self.titles)):
            return False
        if self.modes and mode and mode.lower() not in self.modes:
            return False
        if self.langs and lang and lang.lower() not in self.langs:
            return False
        return True


def _split_csv(val: str) -> tuple[str, ...]:
    return tuple(x.strip().lower() for x in val.split(",") if x.strip())


def _split_kv(line: str) -> tuple[str, str] | None:
    """فصل عبارة الأمر عن الفعل مع دعم الأوقات (10:30) والروابط (https://)."""
    eq_idx = line.find("=")
    # البحث عن أول نقطتين ليستا جزءًا من وقت (10:30) أو بروتوكول (://)
    col_idx = -1
    for m in re.finditer(r":", line):
        i = m.start()
        if line[i : i + 3] == "://":
            continue
        if i > 0 and i + 1 < len(line) and line[i - 1].isdigit() and line[i + 1].isdigit():
            continue
        col_idx = i
        break
    if eq_idx == -1 and col_idx == -1:
        return None
    if eq_idx != -1 and (col_idx == -1 or eq_idx < col_idx):
        return line[:eq_idx], line[eq_idx + 1 :]
    return line[:col_idx], line[col_idx + 1 :]


def split_actions(rhs: str) -> list[str]:
    """تقسيم خطوات الأمر على `,` مع احترام الفاصلة المهرَّبة `\\,`."""
    parts: list[str] = []
    buf: list[str] = []
    i = 0
    n = len(rhs)
    while i < n:
        ch = rhs[i]
        if ch == "\\" and i + 1 < n and rhs[i + 1] in (",", "\\"):
            buf.append(rhs[i + 1])
            i += 2
            continue
        if ch == ",":
            item = "".join(buf).strip()
            if item:
                parts.append(item)
            buf.clear()
            i += 1
            continue
        buf.append(ch)
        i += 1
    item = "".join(buf).strip()
    if item:
        parts.append(item)
    return parts


def _expand_alternations(phrase: str, limit: int = 16) -> list[str]:
    """توسيع البدائل `(افتح|شغل) جوجل` ← `["افتح جوجل", "شغل جوجل"]`."""
    results = [phrase]
    while True:
        next_results: list[str] = []
        expanded = False
        for item in results:
            m = _ALT_RE.search(item)
            if m and "|" in m.group(1):
                expanded = True
                for opt in m.group(1).split("|"):
                    o = opt.strip()
                    cand = (item[: m.start()] + o + item[m.end() :]).strip()
                    if cand:
                        next_results.append(re.sub(r"\s+", " ", cand))
                    if len(next_results) >= limit:
                        break
            else:
                next_results.append(item)
            if len(next_results) >= limit:
                break
        results = next_results
        if not expanded:
            break
    return results


def parse_list_text(text: str) -> dict[str, str]:
    """تحليل ملف قائمة ديناميكية (`.list` / `.talon-list`) → `{مفتاح_مُطبَّع: قيمة_أصلية}`."""
    out: dict[str, str] = {}
    for raw in (text or "").splitlines():
        s = raw.strip()
        if not s or s.startswith("#"):
            continue
        kv = _split_kv(s)
        if kv is None:
            continue
        k, v = kv
        nk = normalize(k)
        val = v.strip()
        if nk and val:
            out[nk] = val
    return out


def parse_rule_text(
    text: str,
    source: str = "<memory>",
    lists: dict[str, dict[str, str]] | None = None,
    errors: list[str] | None = None,
) -> list[TalonRule]:
    """تحليل نص ملف `.mumli` / `.talon` إلى قائمة قواعد منظّمة مع فحص الأخطاء."""
    lines = (text or "").splitlines()
    apps: tuple[str, ...] = ()
    titles: tuple[str, ...] = ()
    modes: tuple[str, ...] = ()
    langs: tuple[str, ...] = ()

    body_start = 0
    for idx, raw in enumerate(lines):
        s = raw.strip()
        if s == "---":
            for hline in lines[:idx]:
                hs = hline.strip()
                if not hs or hs.startswith("#") or ":" not in hs:
                    continue
                hk, hv = hs.split(":", 1)
                hk = hk.strip().lower()
                if hk == "app":
                    apps = _split_csv(hv)
                elif hk == "title":
                    titles = _split_csv(hv)
                elif hk == "mode":
                    modes = _split_csv(hv)
                elif hk == "lang":
                    langs = _split_csv(hv)
            body_start = idx + 1
            break

    rules: list[TalonRule] = []
    for line_no, raw in enumerate(lines[body_start:], start=body_start + 1):
        s = raw.strip()
        if not s or s.startswith("#"):
            continue
        kv = _split_kv(s)
        if kv is None:
            if errors is not None:
                errors.append(f"{source}:{line_no}: ناقص «:» أو «=»")
            continue
        phrase_tpl, rhs = kv
        phrase_tpl = phrase_tpl.strip()
        actions = tuple(split_actions(rhs))
        if not phrase_tpl or not actions:
            if errors is not None:
                errors.append(f"{source}:{line_no}: عبارة أو فعل فارغ")
            continue

        # فحص أمان مبكّر للروابط الثابتة
        for act in actions:
            if act.lower().startswith("url:"):
                u = act[4:].strip()
                if u and "{" not in u and not (
                    u.startswith("https://") or u.startswith("http://")
                ):
                    if errors is not None:
                        errors.append(f"{source}:{line_no}: رابط غير مدعوم ({u[:28]})")

        for phrase in _expand_alternations(phrase_tpl):
            cap_m = _CAPTURE_RE.search(phrase)
            if cap_m is not None:
                pref = normalize(phrase[: cap_m.start()])
                suff = normalize(phrase[cap_m.end() :])
                if not pref and not suff:
                    continue  # منع قاعدة «{text}» عارية تبتلع كل الكلام
                rules.append(
                    TalonRule(
                        source=source,
                        phrase_raw=phrase,
                        phrase_norm="",
                        actions=actions,
                        apps=apps,
                        titles=titles,
                        modes=modes,
                        langs=langs,
                        capture_prefix=pref,
                        capture_suffix=suff,
                    )
                )
                continue

            # قائمة ديناميكية `{list_name}` داخل العبارة
            lm = _LIST_PH_RE.search(phrase)
            if lm is not None and lm.group(1).lower() not in _RESERVED_VARS:
                lname = lm.group(1).lower()
                if lists is not None and lname not in lists:
                    if errors is not None:
                        errors.append(f"{source}:{line_no}: قائمة غير موجودة {{{lname}}}")
                    continue
                pref = normalize(phrase[: lm.start()])
                suff = normalize(phrase[lm.end() :])
                if not pref and not suff:
                    continue
                rules.append(
                    TalonRule(
                        source=source,
                        phrase_raw=phrase,
                        phrase_norm="",
                        actions=actions,
                        apps=apps,
                        titles=titles,
                        modes=modes,
                        langs=langs,
                        capture_prefix=pref,
                        capture_suffix=suff,
                        list_name=lname,
                    )
                )
                continue

            pnorm = normalize(phrase)
            if not pnorm:
                continue
            rules.append(
                TalonRule(
                    source=source,
                    phrase_raw=phrase,
                    phrase_norm=pnorm,
                    actions=actions,
                    apps=apps,
                    titles=titles,
                    modes=modes,
                    langs=langs,
                )
            )
    return rules


def resolve_actions(
    actions: tuple[str, ...],
    captured: str = "",
    clipboard_text: str | None = None,
    list_var: tuple[str, str] | None = None,
) -> list[str]:
    """تعويض `{text}` و`{list}` و`{*_url}` والمتغيرات الحيّة داخل أفعال القاعدة."""
    encoded = urllib.parse.quote_plus(captured) if captured else ""
    out: list[str] = []
    for act in actions:
        a = act
        if list_var is not None:
            lname, lval = list_var
            lenc = urllib.parse.quote_plus(lval) if lval else ""
            a = a.replace(f"{{{lname}_url}}", lenc).replace(f"{{{lname}}}", lval)
        if "{text_url}" in a:
            a = a.replace("{text_url}", encoded)
        if "{text}" in a:
            a = a.replace("{text}", captured)
        a = expand_placeholders(a, clipboard_text=clipboard_text)
        out.append(a)
    return out


class RuleRegistry:
    """مخزن قواعد وقوائم حيّ يراقب مجلد `commands/` ويعيد التحميل عند أي تغيير."""

    def __init__(self, commands_dir: Path):
        self.commands_dir = Path(commands_dir)
        self._sig: tuple[tuple[str, int, int], ...] = ()
        self._rules: list[TalonRule] = []
        self._lists: dict[str, dict[str, str]] = {}
        self.file_count: int = 0
        self.list_count: int = 0
        self.errors: list[str] = []

    def ensure_dir_and_example(self) -> Path:
        self.commands_dir.mkdir(parents=True, exist_ok=True)
        example = self.commands_dir / "example.mumli"
        if not example.exists():
            example.write_text(EXAMPLE_FILE_CONTENT, encoding="utf-8")
        sites = self.commands_dir / "sites.list"
        if not sites.exists():
            sites.write_text(EXAMPLE_LIST_CONTENT, encoding="utf-8")
        return self.commands_dir

    def _scan_by_ext(self, exts: tuple[str, ...]) -> list[Path]:
        if not self.commands_dir.is_dir():
            return []
        files = [
            p
            for p in self.commands_dir.iterdir()
            if p.is_file() and p.suffix.lower() in exts
        ]
        files.sort(key=lambda p: p.name.lower())
        return files

    def reload(self, force: bool = False) -> int:
        """إعادة التحميل فقط إذا تغيّر أي ملف قاعدة أو قائمة (أو مع `force=True`)."""
        rule_files = self._scan_by_ext(RULE_EXTENSIONS)
        list_files = self._scan_by_ext(LIST_EXTENSIONS)
        sig_items: list[tuple[str, int, int]] = []
        for f in (*list_files, *rule_files):
            try:
                st = f.stat()
                sig_items.append((f.name, st.st_mtime_ns, st.st_size))
            except OSError:
                continue
        sig = tuple(sig_items)
        if not force and sig == self._sig:
            return len(self._rules)

        lists: dict[str, dict[str, str]] = {}
        for lf in list_files:
            try:
                txt = lf.read_text(encoding="utf-8", errors="replace")
                lists[lf.stem.lower()] = parse_list_text(txt)
            except OSError as ex:
                print(f"[rules] تعذّرت قراءة القائمة {lf.name}: {ex}", flush=True)

        loaded: list[TalonRule] = []
        errors: list[str] = []
        for rf in rule_files:
            try:
                txt = rf.read_text(encoding="utf-8", errors="replace")
                loaded.extend(parse_rule_text(txt, source=rf.name, lists=lists, errors=errors))
            except OSError as ex:
                errors.append(f"{rf.name}: {ex}")

        loaded.sort(key=lambda r: r.specificity, reverse=True)
        self._sig = sig
        self._lists = lists
        self._rules = loaded
        self.file_count = len(rule_files)
        self.list_count = len(list_files)
        self.errors = errors
        if errors:
            print(f"[rules] تنبيهات التحميل ({len(errors)}): " + " | ".join(errors[:3]), flush=True)
        return len(self._rules)

    @property
    def stats(self) -> dict[str, Any]:
        self.reload()
        return {
            "files": self.file_count,
            "lists": self.list_count,
            "rules": len(self._rules),
            "errors": len(self.errors),
            "error_details": list(self.errors[:10]),
        }

    def match(
        self,
        heard: str,
        window_title: str = "",
        mode: str = "",
        lang: str = "",
        allow_suffix: bool = False,
        clipboard_text: str | None = None,
    ) -> tuple[str, list[str], str] | None:
        """مطابقة عبارة مسموعة. يُرجع `(اسم العرض, [الإجراءات المحلولة], المصدر)` أو None."""
        self.reload()
        if not self._rules:
            return None
        raw_clean = (heard or "").strip()
        norm = normalize(raw_clean)
        if not norm:
            return None

        for rule in self._rules:
            if not rule.matches_context(window_title=window_title, mode=mode, lang=lang):
                continue
            if rule.capture_prefix is None:
                if norm == rule.phrase_norm or (
                    allow_suffix and norm.endswith(" " + rule.phrase_norm)
                ):
                    resolved = resolve_actions(rule.actions, clipboard_text=clipboard_text)
                    return rule.phrase_raw, resolved, rule.source
            else:
                pref = rule.capture_prefix
                suff = rule.capture_suffix
                if pref and not norm.startswith(pref + " "):
                    continue
                inner_norm = norm[len(pref):].strip() if pref else norm
                if suff:
                    if not inner_norm.endswith(" " + suff):
                        continue
                    inner_norm = inner_norm[: -(len(suff) + 1)].strip()
                if not inner_norm:
                    continue
                if rule.list_name is not None:
                    mapping = self._lists.get(rule.list_name) or {}
                    val = mapping.get(inner_norm)
                    if val is None:
                        continue
                    label = rule.phrase_raw.replace(f"{{{rule.list_name}}}", inner_norm)
                    resolved = resolve_actions(
                        rule.actions,
                        captured=inner_norm,
                        clipboard_text=clipboard_text,
                        list_var=(rule.list_name, val),
                    )
                    return label, resolved, rule.source
                # الحفاظ على الإملاء الأصلي (التاء المربوطة/الهمزات/الحروف الكبيرة)
                # بقص نفس عدد الكلمات من النص الخام
                raw_words = raw_clean.split()
                pref_wc = len(pref.split()) if pref else 0
                suff_wc = len(suff.split()) if suff else 0
                end_idx = len(raw_words) - suff_wc if suff_wc else len(raw_words)
                if pref_wc < end_idx <= len(raw_words):
                    captured = " ".join(raw_words[pref_wc:end_idx]).strip(".,،؛;:!?؟")
                else:
                    captured = inner_norm
                if captured:
                    label = rule.phrase_raw.replace("{text}", captured).replace("<text>", captured)
                    resolved = resolve_actions(
                        rule.actions, captured=captured, clipboard_text=clipboard_text
                    )
                    return label, resolved, rule.source
        return None
