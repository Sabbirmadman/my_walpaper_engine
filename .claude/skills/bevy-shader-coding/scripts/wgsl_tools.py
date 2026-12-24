#!/usr/bin/env python3
"""Tools for the bevy-shader-coding WESL/WGSL library (Bevy 0.20+). Python 3 standard library only.

Commands:
  list                     list all library modules and their exported functions
  search TERM...           search library functions and references by name, summary, or @use tags
  bundle SHADER [-o OUT]   inline WESL imports of library modules into a single plain WGSL file
  check [FILES...]         lint WESL/WGSL/Bevy 0.20 rules and validate with naga CLI (if installed)
  index [--check]          regenerate references/library-index.md (or fail if stale)
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

SKILL_DIR = Path(__file__).resolve().parents[1]
LIB_DIR = SKILL_DIR / "wesl"
SHADER_GLOBS = ("*.wesl", "*.wgsl")
REF_DIR = SKILL_DIR / "references"
TEMPLATE_DIR = SKILL_DIR / "templates"
INDEX_PATH = REF_DIR / "library-index.md"

MODULE_ORDER = [
    "common",
    "hash",
    "noise",
    "pattern",
    "sdf2d",
    "sdf3d",
    "operators",
    "domain",
    "raymarch",
    "camera",
    "lighting",
    "color",
    "atmosphere",
    "water",
    "debug",
]

# Bevy 0.20 WESL imports of library modules. Templates live in assets/shaders/ with the library
# copied to assets/shaders/bevy_shader_coding/, so they use "super::". Modules inside the library
# folder import siblings with "super::" too. Absolute asset paths are also accepted.
IMPORT_RE = re.compile(
    r"^import\s+(?:(?:super::)+|/)(?:bevy_shader_coding::)?(\w+)(?:::(?:\{[\s\S]*?\}|\w+))?\s*;\s*$",
    re.MULTILINE,
)
# Any WESL import statement (engine modules such as bevy_pbr::..., or library modules).
WESL_IMPORT_RE = re.compile(r"^import\s+[\s\S]*?;\s*$", re.MULTILINE)
WESL_ENGINE_IMPORT_RE = re.compile(r"^import\s+bevy_\w+[\s\S]*?;\s*$", re.MULTILINE)

# naga_oil syntax used by Bevy <= 0.19; removed in Bevy 0.20.
NAGA_OIL_LEFTOVERS = [
    (re.compile(r"^\s*#import\b", re.M), "naga_oil '#import' directive (Bevy 0.20 uses WESL: 'import bevy_pbr::render::forward_io::VertexOutput;')"),
    (re.compile(r"^\s*#define_import_path\b", re.M), "naga_oil '#define_import_path' (removed in Bevy 0.20; module paths come from the asset path)"),
    (re.compile(r"^\s*#ifdef\b|^\s*#ifndef\b|^\s*#else\b|^\s*#endif\b", re.M), "naga_oil conditional (Bevy 0.20 uses WESL '@if(...)')"),
    (re.compile(r"#\{\w+\}"), "naga_oil '#{CONST}' substitution (Bevy 0.20 uses 'constants::NAME', e.g. '@group(constants::MATERIAL_BIND_GROUP)')"),
]
OLD_BEVY_IMPORTS = [
    (re.compile(r"\bimport\s+bevy_sprite::"), "old 'bevy_sprite::' shader module path (Bevy 0.20 2D materials use 'bevy_sprite_render::mesh2d::...')"),
    (re.compile(r"\bimport\s+bevy_pbr::(?:forward_io|mesh_view_bindings|mesh_view_types|view_transformations|pbr_fragment|pbr_functions|pbr_types)\b"), "old bevy_pbr module path (Bevy 0.20 moved these under 'bevy_pbr::render::...')"),
    (re.compile(r"\bmesh2d_vertex_output\b|\bmesh2d_view_bindings\b"), "old mesh2d module name (Bevy 0.20 uses 'bevy_sprite_render::mesh2d::vertex_output' / 'view_bindings')"),
    (re.compile(r"@group\(\s*2\s*\)"), "hard-coded bind group 2 (Bevy 0.20 material examples use '@group(constants::MATERIAL_BIND_GROUP)'; FullscreenMaterial uses '@group(0) @binding(2)')"),
]

GLSL_LEFTOVERS = [
    (re.compile(r"\b(?:vec2|vec3|vec4|ivec2|ivec3|ivec4|uvec2|uvec3|uvec4|mat2|mat3|mat4)\s*\("), "GLSL vector/matrix constructor (use vec2<f32>(...), mat3x3<f32>(...), etc.)"),
    (re.compile(r"\b(?:iTime|iResolution|iFrame|iMouse|iChannel\d|iGlobalTime)\b"), "Shadertoy uniform leftover (use Bevy globals.time or custom @uniform)"),
    (re.compile(r"\b(?:gl_FragCoord|gl_FragColor|mainImage)\b"), "GLSL/Shadertoy entry-point leftover (use @fragment fn fragment(...) -> @location(0) vec4<f32>)"),
    (re.compile(r"\bmod\s*\("), "GLSL mod() does not exist in WGSL (use mod_f32/mod_v2/mod_v3 from bevy_shader_coding::common; note WGSL % is truncated remainder)"),
    (re.compile(r"\binversesqrt\s*\("), "GLSL inversesqrt() -> use WGSL inverseSqrt()"),
    (re.compile(r"\b(?:dFdx|dFdy)\s*\("), "GLSL dFdx/dFdy -> use WGSL dpdx/dpdy (in uniform control flow)"),
    (re.compile(r"\btexture2D\s*\("), "GLSL texture2D() -> use WGSL textureSample()"),
    (re.compile(r"fract\s*\(\s*sin\s*\(\s*dot\s*\("), "Sine hash detected (GPU-dependent & precision-degrading; use PCG hashes from bevy_shader_coding::hash)"),
]

BEVY_STUB_PRELUDE = """
struct Globals {
    time: f32,
    delta_time: f32,
    frame_count: u32,
}
struct View {
    world_position: vec3<f32>,
}
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}
struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> globals: Globals;
"""

SCENE_MAP_STUB = """
fn scene_map(p: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(length(p) - 1.0, 1.0);
}
"""


@dataclass
class FnDoc:
    module: str
    name: str
    signature: str
    summary: str
    uses: str
    exactness: str


def strip_line_comments(code: str) -> str:
    return re.sub(r"//.*", "", code)


def parse_module_docs(path: Path) -> tuple[str, list[FnDoc]]:
    text = path.read_text(encoding="utf-8")
    mod_name = path.stem
    mod_desc_lines = [
        line[3:].strip()
        for line in text.splitlines()
        if line.startswith("//!")
    ]
    mod_desc = " ".join(mod_desc_lines)

    lines = text.splitlines()
    docs: list[FnDoc] = []
    i = 0
    while i < len(lines):
        if lines[i].startswith("///"):
            doc_lines: list[str] = []
            while i < len(lines) and lines[i].startswith("///"):
                doc_lines.append(lines[i][3:].strip())
                i += 1
            sig_lines: list[str] = []
            while i < len(lines):
                sig_lines.append(lines[i].strip())
                if "{" in lines[i]:
                    break
                i += 1
            sig_raw = " ".join(sig_lines)
            m = re.match(r"fn\s+(\w+)\s*\((.*)\)\s*(?:->\s*([^{]+))?\s*\{", sig_raw)
            if m:
                name = m.group(1)
                params = re.sub(r"\s+", " ", m.group(2).strip())
                ret = (m.group(3) or "void").strip()
                sig = f"fn {name}({params}) -> {ret}"
                summary_parts = [l for l in doc_lines if not l.startswith("@")]
                uses = ""
                exactness = ""
                for l in doc_lines:
                    if l.startswith("@use "):
                        uses = l[5:].strip()
                    elif l.startswith("@exact"):
                        exactness = "@exact"
                    elif l.startswith("@bound"):
                        exactness = "@bound"
                    elif l.startswith("@approx"):
                        exactness = "@approx"
                docs.append(FnDoc(mod_name, name, sig, " ".join(summary_parts), uses, exactness))
        i += 1
    return mod_desc, docs


def load_all_modules() -> dict[str, Path]:
    return {p.stem: p for p in sorted(LIB_DIR.glob("*.wesl"))}


def resolve_imports_recursive(code: str, mods: dict[str, Path], visited: list[str]) -> None:
    for m in IMPORT_RE.finditer(code):
        dep = m.group(1)
        if dep not in mods:
            raise ValueError(f"Unknown module import: bevy_shader_coding::{dep}")
        if dep not in visited:
            dep_code = mods[dep].read_text(encoding="utf-8")
            resolve_imports_recursive(dep_code, mods, visited)
            if dep not in visited:
                visited.append(dep)


def bundle_code(shader_text: str, mods: dict[str, Path], include_self_mod: str | None = None) -> str:
    visited: list[str] = []
    resolve_imports_recursive(shader_text, mods, visited)
    if include_self_mod and include_self_mod in visited:
        visited.remove(include_self_mod)

    parts: list[str] = []
    for dep in visited:
        raw = mods[dep].read_text(encoding="utf-8")
        cleaned = IMPORT_RE.sub("", raw).strip()
        parts.append(f"// === bevy_shader_coding::{dep} ===\n{cleaned}")

    main_cleaned = IMPORT_RE.sub("", shader_text).strip()
    parts.append(main_cleaned)
    return "\n\n".join(parts) + "\n"


def find_naga() -> str | None:
    found = shutil.which("naga")
    if found:
        return found
    cargo_naga = Path.home() / ".cargo" / "bin" / "naga"
    if cargo_naga.exists():
        return str(cargo_naga)
    return None


def lint_file(path: Path, is_library: bool) -> list[str]:
    text = path.read_text(encoding="utf-8")
    errors: list[str] = []

    for pattern, msg in NAGA_OIL_LEFTOVERS + OLD_BEVY_IMPORTS:
        for m in pattern.finditer(text):
            line_no = text[: m.start()].count("\n") + 1
            errors.append(f"{path}:{line_no}: {msg}")

    # WESL requires imports to come before any declaration.
    seen_decl = False
    in_import = False
    for idx, line in enumerate(text.splitlines(), 1):
        s = line.strip()
        if not s or s.startswith("//"):
            continue
        if in_import:
            if ";" in s:
                in_import = False
            continue
        if s.startswith("import "):
            if seen_decl:
                errors.append(f"{path}:{idx}: WESL imports must come before any declaration")
            if ";" not in s:
                in_import = True
            continue
        seen_decl = True

    code_only = strip_line_comments(text)
    for pattern, msg in GLSL_LEFTOVERS:
        for m in pattern.finditer(code_only):
            line_no = code_only[: m.start()].count("\n") + 1
            errors.append(f"{path}:{line_no}: {msg} (matched '{m.group(0).strip()}')")

    for struct_m in re.finditer(r"struct\s+(\w+)\s*\{([^}]*)\}", code_only):
        sname, body = struct_m.group(1), struct_m.group(2)
        if re.search(rf"var<uniform>\s+\w+\s*:\s*{sname}\b", code_only):
            if "vec3<f32>" in body and "_pad" not in body:
                errors.append(
                    f"{path}: uniform struct '{sname}' uses vec3<f32> (16-byte alignment pitfall in WGSL/WebGPU; prefer vec4<f32> or explicit _pad fields)"
                )

    return errors


def validate_with_naga(path: Path, mods: dict[str, Path], naga_bin: str) -> str | None:
    text = path.read_text(encoding="utf-8")
    is_lib = path.parent.resolve() == LIB_DIR.resolve()
    bundled = bundle_code(text, mods, include_self_mod=path.stem if is_lib else None)

    has_bevy_imports = bool(WESL_ENGINE_IMPORT_RE.search(bundled))
    bundled = WESL_IMPORT_RE.sub("", bundled)
    # The constants:: namespace is injected by Bevy 0.20's shader cache; rewrite it for naga.
    uses_material_group = "constants::MATERIAL_BIND_GROUP" in bundled
    bundled = bundled.replace("constants::MATERIAL_BIND_GROUP", "MATERIAL_BIND_GROUP")

    prelude = ""
    if uses_material_group:
        prelude += "const MATERIAL_BIND_GROUP: u32 = 2u;\n"
    if has_bevy_imports:
        prelude += BEVY_STUB_PRELUDE
    code_nc = strip_line_comments(bundled)
    if "scene_map(" in code_nc and "fn scene_map(" not in code_nc:
        prelude += SCENE_MAP_STUB

    final_wgsl = prelude + "\n" + bundled

    with tempfile.NamedTemporaryFile("w", suffix=".wgsl", delete=False, encoding="utf-8") as tmp:
        tmp.write(final_wgsl)
        tmp_path = tmp.name

    try:
        proc = subprocess.run([naga_bin, tmp_path], capture_output=True, text=True, check=False)
        if proc.returncode != 0:
            return (proc.stderr or proc.stdout).strip()
        return None
    finally:
        try:
            os.unlink(tmp_path)
        except OSError:
            pass


def generate_index(mods: dict[str, Path]) -> str:
    ordered = [m for m in MODULE_ORDER if m in mods] + [m for m in sorted(mods) if m not in MODULE_ORDER]
    lines = [
        "# Bevy WESL/WGSL Library Index",
        "",
        "Auto-generated from `skills/bevy-shader-coding/wesl/*.wesl` via `python3 scripts/wgsl_tools.py index`.",
        "",
        "Import any function in a Bevy 0.20 WESL shader (with the library copied to `assets/shaders/bevy_shader_coding/`) with:",
        "",
        "```wesl",
        "import super::bevy_shader_coding::<module>::{fn_a, fn_b};",
        "```",
        "",
        "Or bundle dependencies into a single standalone plain WGSL file with `python3 scripts/wgsl_tools.py bundle <shader.wesl> -o out.wgsl`.",
        "",
    ]
    total_fns = 0
    for mod in ordered:
        desc, docs = parse_module_docs(mods[mod])
        total_fns += len(docs)
        lines.append(f"## `bevy_shader_coding::{mod}`")
        if desc:
            lines.append("")
            lines.append(desc)
        lines.append("")
        lines.append("| Function | Exactness | Uses / Summary |")
        lines.append("|---|---|---|")
        for d in docs:
            info = d.summary
            if d.uses:
                info = f"{info} *Use: {d.uses}*" if info else f"*Use: {d.uses}*"
            lines.append(f"| `{d.signature}` | {d.exactness} | {info} |")
        lines.append("")
    lines.insert(3, f"Contains **{total_fns} documented functions across {len(ordered)} modules**.")
    lines.insert(4, "")
    return "\n".join(lines)


def cmd_list(mods: dict[str, Path]) -> int:
    ordered = [m for m in MODULE_ORDER if m in mods] + [m for m in sorted(mods) if m not in MODULE_ORDER]
    total = 0
    for mod in ordered:
        _, docs = parse_module_docs(mods[mod])
        total += len(docs)
        names = ", ".join(d.name for d in docs)
        print(f"{mod:12s} ({len(docs):2d}): {names}")
    print(f"\nTotal: {total} functions across {len(ordered)} modules.")
    return 0


def cmd_search(mods: dict[str, Path], terms: list[str]) -> int:
    q = [t.lower() for t in terms]
    hits = 0
    for mod, path in sorted(mods.items()):
        _, docs = parse_module_docs(path)
        for d in docs:
            hay = f"{mod} {d.name} {d.signature} {d.summary} {d.uses}".lower()
            if all(t in hay for t in q):
                hits += 1
                print(f"[{mods[mod].parent.name}/{mods[mod].name}] {d.signature}")
                if d.summary:
                    print(f"    {d.summary}")
                if d.uses:
                    print(f"    @use {d.uses}")
    if REF_DIR.exists():
        for ref in sorted(REF_DIR.glob("*.md")):
            text = ref.read_text(encoding="utf-8")
            if all(t in text.lower() for t in q):
                hits += 1
                title = next((l.lstrip("# ").strip() for l in text.splitlines() if l.startswith("# ")), ref.name)
                print(f"[references/{ref.name}] {title}")
    if hits == 0:
        print("No matches found.")
    return 0


def cmd_bundle(mods: dict[str, Path], shader: Path, out: Path | None) -> int:
    bundled = bundle_code(shader.read_text(encoding="utf-8"), mods)
    if out:
        out.write_text(bundled, encoding="utf-8")
        print(f"Bundled -> {out} ({len(bundled.splitlines())} lines)")
    else:
        sys.stdout.write(bundled)
    return 0


def cmd_check(mods: dict[str, Path], files: list[Path], require_naga: bool) -> int:
    targets: list[Path] = []
    if files:
        targets = files
    else:
        for g in SHADER_GLOBS:
            targets.extend(sorted(LIB_DIR.glob(g)))
            if TEMPLATE_DIR.exists():
                targets.extend(sorted(TEMPLATE_DIR.rglob(g)))

    naga_bin = find_naga()
    if require_naga and not naga_bin:
        print("ERROR: --require-naga specified, but 'naga' CLI was not found in PATH or ~/.cargo/bin.", file=sys.stderr)
        return 1

    all_errors: list[str] = []
    naga_ok = 0
    for p in targets:
        is_lib = p.parent.resolve() == LIB_DIR.resolve()
        all_errors.extend(lint_file(p, is_library=is_lib))
        if naga_bin:
            err = validate_with_naga(p, mods, naga_bin)
            if err:
                all_errors.append(f"{p}: naga validation failed:\n{err}")
            else:
                naga_ok += 1

    if all_errors:
        for e in all_errors:
            print(f"ERROR: {e}", file=sys.stderr)
        print(f"\nChecked {len(targets)} WGSL files: {len(all_errors)} error(s).", file=sys.stderr)
        return 1

    naga_msg = f" (naga validated {naga_ok}/{len(targets)})" if naga_bin else " (static lint only; install naga-cli for compiler validation)"
    print(f"OK: {len(targets)} shader files passed all checks{naga_msg}.")
    return 0


def cmd_index(mods: dict[str, Path], check_only: bool) -> int:
    content = generate_index(mods)
    if check_only:
        if not INDEX_PATH.exists() or INDEX_PATH.read_text(encoding="utf-8") != content:
            print("ERROR: references/library-index.md is out of date. Run: python3 scripts/wgsl_tools.py index", file=sys.stderr)
            return 1
        print("OK: references/library-index.md is up to date.")
        return 0
    INDEX_PATH.parent.mkdir(parents=True, exist_ok=True)
    INDEX_PATH.write_text(content, encoding="utf-8")
    print(f"Wrote {INDEX_PATH} ({len(content.splitlines())} lines)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Bevy WGSL shader library CLI")
    sub = parser.add_subparsers(dest="cmd", required=True)

    sub.add_parser("list", help="List WGSL modules and exported functions")

    p_search = sub.add_parser("search", help="Search WGSL functions and references")
    p_search.add_argument("terms", nargs="+")

    p_bundle = sub.add_parser("bundle", help="Bundle #import bevy_shader_coding::* into one WGSL file")
    p_bundle.add_argument("shader", type=Path)
    p_bundle.add_argument("-o", "--output", type=Path, default=None)

    p_check = sub.add_parser("check", help="Lint and optionally validate WGSL files with naga")
    p_check.add_argument("files", nargs="*", type=Path)
    p_check.add_argument("--require-naga", action="store_true")

    p_index = sub.add_parser("index", help="Regenerate references/library-index.md")
    p_index.add_argument("--check", action="store_true")

    args = parser.parse_args()
    mods = load_all_modules()

    if args.cmd == "list":
        return cmd_list(mods)
    if args.cmd == "search":
        return cmd_search(mods, args.terms)
    if args.cmd == "bundle":
        return cmd_bundle(mods, args.shader, args.output)
    if args.cmd == "check":
        return cmd_check(mods, args.files, args.require_naga)
    if args.cmd == "index":
        return cmd_index(mods, args.check)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
