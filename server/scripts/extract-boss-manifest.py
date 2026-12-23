#!/usr/bin/env python3
"""Generate the Rust legacy boss catalog from both AWN and Java gốc baselines."""

from __future__ import annotations

import argparse
import ast
import re
from dataclasses import dataclass
from pathlib import Path
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

ROOT = Path(__file__).resolve().parents[1]
JAVA_ROOT_SRC = ROOT.parent / "src"
JAVA_ROOT_AWN = ROOT.parent.parent / "AWN_Version" / "src"
OUTPUT = ROOT / "crates" / "nro-content" / "src" / "boss_manifest_generated.rs"
AWN_COLLISION_OFFSET = -10000


def strip_comments(source: str) -> str:
    result: list[str] = []
    index = 0
    state = "code"
    while index < len(source):
        char = source[index]
        following = source[index + 1] if index + 1 < len(source) else ""
        if state == "code":
            if char == '"':
                result.append(char)
                state = "string"
                index += 1
            elif char == "'":
                result.append(char)
                state = "char"
                index += 1
            elif char == "/" and following == "/":
                state = "line_comment"
                index += 2
            elif char == "/" and following == "*":
                state = "block_comment"
                index += 2
            else:
                result.append(char)
                index += 1
        elif state in {"string", "char"}:
            result.append(char)
            index += 1
            if char == "\\" and index < len(source):
                result.append(source[index])
                index += 1
            elif (state == "string" and char == '"') or (state == "char" and char == "'"):
                state = "code"
        elif state == "line_comment":
            if char in "\r\n":
                result.append(char)
                state = "code"
            index += 1
        else:
            if char == "*" and following == "/":
                state = "code"
                index += 2
            else:
                index += 1
    return "".join(result)


def balanced_content(source: str, open_index: int, opening: str = "(", closing: str = ")") -> tuple[str, int]:
    if source[open_index] != opening:
        raise ValueError(f"expected {opening!r} at {open_index}")
    depth = 1
    index = open_index + 1
    state = "code"
    while index < len(source):
        char = source[index]
        if state == "code":
            if char == '"':
                state = "string"
            elif char == "'":
                state = "char"
            elif char == opening:
                depth += 1
            elif char == closing:
                depth -= 1
                if depth == 0:
                    return source[open_index + 1 : index], index + 1
        elif state in {"string", "char"}:
            if char == "\\":
                index += 1
            elif (state == "string" and char == '"') or (state == "char" and char == "'"):
                state = "code"
        index += 1
    raise ValueError(f"unterminated {opening}{closing} block")


def split_top_level(source: str) -> list[str]:
    result: list[str] = []
    start = 0
    depth = {"(": 0, "[": 0, "{": 0}
    matching = {")": "(", "]": "[", "}": "{"}
    state = "code"
    index = 0
    while index < len(source):
        char = source[index]
        if state == "string":
            if char == "\\":
                index += 1
            elif char == '"':
                state = "code"
        elif state == "char":
            if char == "\\":
                index += 1
            elif char == "'":
                state = "code"
        elif char == '"':
            state = "string"
        elif char == "'":
            state = "char"
        elif char in depth:
            depth[char] += 1
        elif char in matching:
            depth[matching[char]] -= 1
        elif char == "," and all(value == 0 for value in depth.values()):
            result.append(source[start:index].strip())
            start = index + 1
        index += 1
    result.append(source[start:].strip())
    return result


def java_string(token: str) -> str:
    token = token.strip()
    if not (token.startswith('"') and token.endswith('"')):
        return token
    source = token[1:-1]
    result: list[str] = []
    index = 0
    escapes = {
        "b": "\b",
        "t": "\t",
        "n": "\n",
        "f": "\f",
        "r": "\r",
        '"': '"',
        "'": "'",
        "\\": "\\",
    }
    while index < len(source):
        char = source[index]
        if char != "\\":
            result.append(char)
            index += 1
            continue
        index += 1
        if index >= len(source):
            result.append("\\")
            break
        escaped = source[index]
        if escaped == "u":
            while index < len(source) and source[index] == "u":
                index += 1
            digits = source[index : index + 4]
            if len(digits) == 4 and all(char in "0123456789abcdefABCDEF" for char in digits):
                result.append(chr(int(digits, 16)))
                index += 4
                continue
            result.append("\\u")
            continue
        result.append(escapes.get(escaped, escaped))
        index += 1
    return "".join(result)


def java_strings(expression: str) -> list[str]:
    values: list[str] = []
    index = 0
    while index < len(expression):
        if expression[index] != '"':
            index += 1
            continue
        start = index
        index += 1
        while index < len(expression):
            if expression[index] == "\\":
                index += 2
            elif expression[index] == '"':
                index += 1
                values.append(java_string(expression[start:index]))
                break
            else:
                index += 1
    return values


def rust_string(value: str) -> str:
    result = ['"']
    for char in value:
        codepoint = ord(char)
        if char == '"':
            result.append('\\"')
        elif char == "\\":
            result.append("\\\\")
        elif char == "\n":
            result.append("\\n")
        elif char == "\r":
            result.append("\\r")
        elif char == "\t":
            result.append("\\t")
        elif codepoint < 32 or codepoint == 127:
            result.append(f"\\u{{{codepoint:X}}}")
        else:
            result.append(char)
    result.append('"')
    return "".join(result)


class IntegerEvaluator(ast.NodeVisitor):
    def __init__(self, values: dict[str, int]) -> None:
        self.values = values

    def visit_Expression(self, node: ast.Expression) -> int:
        return int(self.visit(node.body))

    def visit_Constant(self, node: ast.Constant) -> int:
        if isinstance(node.value, int):
            return node.value
        raise ValueError(f"unsupported constant: {node.value!r}")

    def visit_Name(self, node: ast.Name) -> int:
        if node.id in self.values:
            return self.values[node.id]
        raise KeyError(node.id)

    def visit_UnaryOp(self, node: ast.UnaryOp) -> int:
        operand = int(self.visit(node.operand))
        if isinstance(node.op, ast.USub):
            return -operand
        if isinstance(node.op, ast.UAdd):
            return operand
        if isinstance(node.op, ast.Invert):
            return ~operand
        raise ValueError(f"unsupported unary op: {type(node.op).__name__}")

    def visit_BinOp(self, node: ast.BinOp) -> int:
        left = int(self.visit(node.left))
        right = int(self.visit(node.right))
        if isinstance(node.op, ast.Add):
            return left + right
        if isinstance(node.op, ast.Sub):
            return left - right
        if isinstance(node.op, ast.Mult):
            return left * right
        if isinstance(node.op, ast.FloorDiv):
            return left // right
        if isinstance(node.op, ast.Mod):
            return left % right
        if isinstance(node.op, ast.BitOr):
            return left | right
        if isinstance(node.op, ast.BitAnd):
            return left & right
        if isinstance(node.op, ast.BitXor):
            return left ^ right
        if isinstance(node.op, ast.LShift):
            return left << right
        if isinstance(node.op, ast.RShift):
            return left >> right
        raise ValueError(f"unsupported binary op: {type(node.op).__name__}")

    def generic_visit(self, node: ast.AST) -> int:
        raise ValueError(f"unsupported integer expression: {type(node).__name__}")


def integer(expression: str, values: dict[str, int]) -> int:
    expression = re.sub(r"\((?:byte|short|int|long)\)", "", expression.strip())
    expression = re.sub(r"(?<=\d)[lL]\b", "", expression)
    qualified: dict[str, int] = {}
    for key, value in values.items():
        alias = re.sub(r"[^A-Za-z0-9_]", "_", key)
        qualified[alias] = value
        expression = expression.replace(key, alias)
    tree = ast.parse(expression, mode="eval")
    return int(IntegerEvaluator(qualified).visit(tree))


def integer_constants(path: Path, namespace: str) -> dict[str, int]:
    if not path.is_file():
        return {}
    source = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
    pending = {
        match.group(1): match.group(2).strip()
        for match in re.finditer(
            r"(?:public|private|protected)\s+static\s+final\s+(?:byte|short|int|long)\s+(\w+)\s*=\s*([^;]+);",
            source,
        )
    }
    result: dict[str, int] = {}
    while pending:
        progress = False
        for name, expression in list(pending.items()):
            aliases = dict(result)
            aliases.update({f"{namespace}.{key}": value for key, value in result.items()})
            try:
                value = integer(expression, aliases)
            except (KeyError, SyntaxError, ValueError):
                continue
            result[name] = value
            del pending[name]
            progress = True
        if not progress:
            break
    namespaced = {f"{namespace}.{name}": value for name, value in result.items()}
    namespaced.update(result)
    return namespaced


def integer_array(expression: str, values: dict[str, int]) -> list[int]:
    brace = expression.find("{")
    if brace < 0:
        return []
    content, _ = balanced_content(expression, brace, "{", "}")
    result: list[int] = []
    for token in split_top_level(content):
        if not token or "{" in token:
            continue
        result.append(integer(token, values))
    return result


def integer_matrix(expression: str, values: dict[str, int]) -> list[list[int]]:
    brace = expression.find("{")
    if brace < 0:
        return []
    content, _ = balanced_content(expression, brace, "{", "}")
    result: list[list[int]] = []
    index = 0
    while index < len(content):
        if content[index] != "{":
            index += 1
            continue
        inner, end = balanced_content(content, index, "{", "}")
        row: list[int] = []
        for token in split_top_level(inner):
            if not token:
                continue
            random_range = re.fullmatch(r"Util\.nextInt\((.+),\s*(.+)\)", token.strip(), re.DOTALL)
            if random_range:
                row.append(integer(random_range.group(1), values))
                row.append(integer(random_range.group(2), values))
            else:
                row.append(integer(token, values))
        result.append(row)
        index = end
    return result


@dataclass
class Phase:
    key: str
    name: str
    gender: int
    outfit: list[int]
    attack: int
    hp: list[int]
    maps: list[int]
    skills: list[list[int]]
    start_chat: list[str]
    middle_chat: list[str]
    end_chat: list[str]
    rest_seconds: int
    appear_type: str
    companions: list[int]
    dynamic: bool


def parse_appear_type(token: str) -> str:
    t = token.strip().upper()
    if "APPEAR_WITH_ANOTHER" in t:
        return "AppearWithAnother"
    if "ANOTHER_LEVEL" in t:
        return "AnotherLevel"
    if "CALL_BY_ANOTHER" in t:
        return "CallByAnother"
    return "Default"


def resolve_skill_matrix(
    expression: str,
    values: dict[str, int],
    skill_arrays: dict[str, list[list[int]]],
    skill_generators: dict[str, tuple[int, int, int]] | None = None,
) -> list[list[int]]:
    expression = expression.strip()
    cast = re.match(r"^\(\s*int\s*\[\s*\]\s*\[\s*\]\s*\)\s*", expression)
    if cast:
        return resolve_skill_matrix(expression[cast.end():], values, skill_arrays, skill_generators)
    if expression.startswith("("):
        content, end = balanced_content(expression, 0)
        if end == len(expression):
            return resolve_skill_matrix(content, values, skill_arrays, skill_generators)
    if expression in skill_arrays:
        return [row.copy() for row in skill_arrays[expression]]
    combined = re.fullmatch(r"(?:utils\.)?Util\.addArray\s*\((.*)\)", expression, re.DOTALL)
    if combined:
        return [
            row
            for argument in split_top_level(combined.group(1))
            for row in resolve_skill_matrix(argument, values, skill_arrays, skill_generators)
        ]
    generated = re.fullmatch(r"(\w+)\s*\((.*)\)", expression, re.DOTALL)
    if generated and skill_generators and generated.group(1) in skill_generators:
        first_point, last_point, cooldown = skill_generators[generated.group(1)]
        templates = [integer(argument, values) for argument in split_top_level(generated.group(2)) if argument.strip()]
        return [[template, point, cooldown] for template in templates for point in range(first_point, last_point + 1)]
    literal = re.match(r"(?:new\s+int\s*\[\s*\]\s*\[\s*\]\s*)?\{", expression)
    if literal is None:
        raise ValueError(f"unresolved boss skill array: {expression}")
    matrix_end = balanced_content(expression, literal.end() - 1, "{", "}")[1]
    if matrix_end != len(expression):
        raise ValueError(f"unresolved boss skill expression: {expression}")
    return integer_matrix(expression, values)

def extract_skill_generators(source: str, values: dict[str, int]) -> dict[str, tuple[int, int, int]]:
    generators: dict[str, tuple[int, int, int]] = {}
    header_pattern = re.compile(
        r"(?:private|protected|public)\s+static\s+int\s*\[\s*\]\s*\[\s*\]\s+(\w+)"
        r"\s*\(\s*int\s*\.\.\.\s*(\w+)\s*\)\s*\{"
    )
    body_pattern = re.compile(r"""
        \s*int\s*\[\s*\]\s*\[\s*\]\s+(?P<matrix_var>\w+)\s*=\s*new\s+int\s*\[
            \s*(?P<parameter>\w+)\s*\.\s*length\s*\*\s*(?P<capacity>[^\]]+)
        \]\s*\[\s*3\s*\]\s*;
        \s*int\s+(?P<cursor_var>\w+)\s*=\s*0\s*;
        \s*for\s*\(\s*int\s+(?P<template_var>\w+)\s*:\s*(?P=parameter)\s*\)\s*\{
            \s*for\s*\(\s*int\s+(?P<point_var>\w+)\s*=\s*(?P<first_point>[^;]+)\s*;
                \s*(?P=point_var)\s*<=\s*(?P<last_point>[^;]+)\s*;
                \s*(?P=point_var)\s*\+\+\s*\)\s*\{
                \s*(?P=matrix_var)\s*\[\s*(?P=cursor_var)\s*\+\+\s*\]\s*=\s*new\s+int\s*\[\s*\]\s*\{
                    \s*(?P=template_var)\s*,\s*(?P=point_var)\s*,\s*(?P<cooldown>[^{};]+)
                \}\s*;
            \s*\}
        \s*\}
        \s*return\s+(?P=matrix_var)\s*;\s*
    """, re.DOTALL | re.VERBOSE)
    for header in header_pattern.finditer(source):
        body, _ = balanced_content(source, header.end() - 1, "{", "}")
        matched = body_pattern.fullmatch(body)
        if matched is None or matched.group("parameter") != header.group(2):
            continue
        try:
            first_point = integer(matched.group("first_point"), values)
            last_point = integer(matched.group("last_point"), values)
            capacity = integer(matched.group("capacity"), values)
            cooldown = integer(matched.group("cooldown"), values)
        except (KeyError, SyntaxError, ValueError):
            continue
        if first_point > last_point or capacity != last_point - first_point + 1:
            continue
        generators[header.group(1)] = (first_point, last_point, cooldown)
    return generators

def extract_skill_arrays(source: str, values: dict[str, int]) -> dict[str, list[list[int]]]:
    skill_arrays: dict[str, list[list[int]]] = {}
    pattern = r"(?:private|protected|public)\s+static\s+final\s+int\s*\[\]\s*\[\]\s+(\w+)\s*="
    for match in re.finditer(pattern, source):
        initializer = re.match(r"\s*(?:new\s+int\s*\[\]\s*\[\]\s*)?\{", source[match.end():])
        if initializer is None:
            continue
        brace = match.end() + initializer.end() - 1
        content, _ = balanced_content(source, brace, "{", "}")
        skill_arrays[match.group(1)] = integer_matrix("{" + content + "}", values)
    return skill_arrays

def phase_from_arguments(
    key: str,
    arguments: list[str],
    values: dict[str, int],
    skill_arrays: dict[str, list[list[int]]],
    allow_dynamic: bool = False,
    skill_generators: dict[str, tuple[int, int, int]] | None = None,
) -> Phase:
    if len(arguments) < 10:
        raise ValueError(f"{key}: expected at least 10 BossData arguments, got {len(arguments)}")
    dynamic = False

    def scalar(expression: str, default: int = 0) -> int:
        nonlocal dynamic
        try:
            return integer(expression, values)
        except (KeyError, SyntaxError, ValueError):
            dynamic = True
            return default

    def array(expression: str) -> list[int]:
        nonlocal dynamic
        try:
            return integer_array(expression, values)
        except (KeyError, SyntaxError, ValueError):
            dynamic = True
            return []

    try:
        skills = resolve_skill_matrix(arguments[6], values, skill_arrays, skill_generators)
    except (KeyError, SyntaxError, ValueError):
        dynamic = True
        skills = []

    rest_seconds = 0
    appear_type = "Default"
    companions: list[int] = []

    if len(arguments) > 10:
        for extra in arguments[10:]:
            extra_clean = extra.strip()
            if "typeappear" in extra_clean.lower() or "appeartype" in extra_clean.lower():
                appear_type = parse_appear_type(extra_clean)
            elif "{" in extra_clean:
                companions = array(extra_clean)
            else:
                val = scalar(extra_clean)
                if val > 0 and rest_seconds == 0:
                    rest_seconds = val

    return Phase(
        key=key,
        name=java_string(arguments[0]),
        gender=scalar(arguments[1], 3),
        outfit=array(arguments[2]),
        attack=scalar(arguments[3]),
        hp=array(arguments[4]),
        maps=array(arguments[5]),
        skills=skills,
        start_chat=java_strings(arguments[7]),
        middle_chat=java_strings(arguments[8]),
        end_chat=java_strings(arguments[9]),
        rest_seconds=rest_seconds,
        appear_type=appear_type,
        companions=companions,
        dynamic=dynamic,
    )


def extract_phases_from_file(path: Path, values: dict[str, int]) -> dict[str, Phase]:
    if not path.is_file():
        return {}
    source = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
    skill_arrays = extract_skill_arrays(source, values)
    skill_generators = extract_skill_generators(source, values)

    pattern = re.compile(r"public\s+static\s+final\s+BossData\s+(\w+)\s*=\s*new\s+BossData\s*\(")
    phases: dict[str, Phase] = {}
    for match in pattern.finditer(source):
        arguments_source, _ = balanced_content(source, match.end() - 1)
        arguments = split_top_level(arguments_source)
        key = match.group(1)
        phases[key] = phase_from_arguments(key, arguments, values, skill_arrays, True, skill_generators)
    return phases


@dataclass
class Manifest:
    source: str
    legacy_id: int
    boss_type: str
    notify_disabled: bool
    zone_01_spawn_disabled: bool
    phases: list[Phase]


def parse_manifests_from_roots(
    roots: list[tuple[Path, Path]],
    phases: dict[str, Phase],
    values: dict[str, int],
    boss_ids: dict[str, int],
    boss_types: dict[str, str],
) -> dict[int, Manifest]:
    manifests: dict[int, Manifest] = {}
    for base_root, search_dir in roots:
        if not search_dir.is_dir():
            continue
        for path in sorted(search_dir.rglob("*.java")):
            source = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
            skill_arrays = extract_skill_arrays(source, values)
            skill_generators = extract_skill_generators(source, values)
            chosen: list[str] | None = None
            search = 0
            while True:
                position = source.find("super(", search)
                if position < 0:
                    break
                content, end = balanced_content(source, position + len("super"))
                arguments = split_top_level(content)
                if "BossesData." in content or "new BossData" in content:
                    chosen = arguments
                    break
                search = end
            if path.stem == "SO1" and "GinyuForce" in path.parts:
                chosen = ["BossID.SO_1", "false", "true", "BossesData.SO_1"]

            if chosen is None:
                continue

            id_name: str | None = None
            for argument in chosen:
                match = re.search(r"BossID\.(\w+)", argument.strip())
                if match:
                    id_name = match.group(1)
                    break
            if id_name is None:
                for argument in chosen:
                    token = argument.strip()
                    if token in boss_ids and token not in boss_types:
                        id_name = token
                        break
            if id_name is None or id_name not in boss_ids:
                continue

            manifest_phases: list[Phase] = []
            inline_index = 0
            for argument in chosen:
                reference = re.search(r"BossesData\.(\w+)", argument.strip())
                if reference and reference.group(1) in phases:
                    manifest_phases.append(phases[reference.group(1)])
                    continue
                inline = argument.find("new BossData")
                if inline >= 0:
                    open_index = argument.find("(", inline)
                    content, _ = balanced_content(argument, open_index)
                    manifest_phases.append(
                        phase_from_arguments(
                            f"{path.stem}_INLINE_{inline_index}",
                            split_top_level(content),
                            values,
                            skill_arrays,
                            True,
                            skill_generators,
                        )
                    )
                    inline_index += 1
            if not manifest_phases:
                continue

            boss_type = "Default"
            for argument in chosen:
                token = argument.strip().removeprefix("BossType.")
                if token in boss_types:
                    boss_type = boss_types[token]
                    break
            booleans = [argument.strip() == "true" for argument in chosen if argument.strip() in {"true", "false"}]
            relative = path.relative_to(base_root).with_suffix("").as_posix().replace("/", ".")
            legacy_id = boss_ids[id_name]
            manifests[legacy_id] = Manifest(
                source=relative,
                legacy_id=legacy_id,
                boss_type=boss_type,
                notify_disabled=booleans[0] if booleans else False,
                zone_01_spawn_disabled=booleans[1] if len(booleans) > 1 else False,
                phases=manifest_phases,
            )
    return manifests


def rust_i32_slice(values: list[int]) -> str:
    return "&[" + ", ".join(str(value) for value in values) + "]"


def rust_string_slice(values: list[str]) -> str:
    return "&[" + ", ".join(rust_string(value) for value in values) + "]"


def render(manifests: list[Manifest]) -> str:
    lines = [
        "// @generated by scripts/extract-boss-manifest.py; do not edit by hand.",
        "#[allow(clippy::unreadable_literal)]",
        "pub(super) const GENERATED_LEGACY_BOSSES: &[LegacyBossManifest] = &[",
    ]
    for manifest in sorted(manifests, key=lambda m: (m.boss_type, m.legacy_id, m.source)):
        lines.extend(
            [
                "    LegacyBossManifest {",
                f"        source: {rust_string(manifest.source)},",
                f"        legacy_id: {manifest.legacy_id},",
                f"        boss_type: LegacyBossType::{manifest.boss_type},",
                f"        notify_disabled: {str(manifest.notify_disabled).lower()},",
                f"        zone_01_spawn_disabled: {str(manifest.zone_01_spawn_disabled).lower()},",
                "        phases: &[",
            ]
        )
        for phase in manifest.phases:
            lines.extend(
                [
                    "            LegacyBossPhase {",
                    f"                source_key: {rust_string(phase.key)},",
                    f"                name: {rust_string(phase.name)},",
                    f"                gender: {phase.gender},",
                    f"                outfit: {rust_i32_slice(phase.outfit)},",
                    f"                attack: {phase.attack},",
                    f"                hp: {rust_i32_slice(phase.hp)},",
                    f"                map_ids: {rust_i32_slice(phase.maps)},",
                    "                skills: &[",
                ]
            )
            for skill in phase.skills:
                template = skill[0] if skill else -1
                point = skill[1] if len(skill) > 1 else 1
                cooldown = skill[2] if len(skill) > 2 else -1
                cooldown_max = skill[3] if len(skill) > 3 else cooldown
                lines.append(
                    "                    LegacyBossSkill { "
                    f"template_id: {template}, point: {point}, cooldown_min_ms: {cooldown}, "
                    f"cooldown_max_ms: {cooldown_max} "
                    "},"
                )
            lines.extend(
                [
                    "                ],",
                    f"                start_chat: {rust_string_slice(phase.start_chat)},",
                    f"                middle_chat: {rust_string_slice(phase.middle_chat)},",
                    f"                end_chat: {rust_string_slice(phase.end_chat)},",
                    f"                rest_seconds: {phase.rest_seconds},",
                    f"                appear_type: LegacyAppearType::{phase.appear_type},",
                    f"                companions: {rust_i32_slice(phase.companions)},",
                    f"                dynamic_stats: {str(phase.dynamic).lower()},",
                    "            },",
                ]
            )
        lines.append("        ],")
        lines.append("    },")
    lines.append("];")
    lines.append("")
    return "\n".join(lines)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="verify that the committed Rust catalog matches the Java baseline",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()

    if not JAVA_ROOT_SRC.is_dir():
        raise SystemExit(f"Java reference directory missing: {JAVA_ROOT_SRC}")

    src_values: dict[str, int] = {}
    src_values.update(integer_constants(JAVA_ROOT_SRC / "consts" / "ConstPlayer.java", "ConstPlayer"))
    src_values.update(integer_constants(JAVA_ROOT_SRC / "skill" / "Skill.java", "Skill"))
    src_values.update(integer_constants(JAVA_ROOT_SRC / "boss" / "BossID.java", "BossID"))
    src_values.update(integer_constants(JAVA_ROOT_SRC / "boss" / "BossesData.java", "BossesData"))

    awn_values: dict[str, int] = {}
    if JAVA_ROOT_AWN.is_dir():
        awn_values.update(integer_constants(JAVA_ROOT_AWN / "consts" / "ConstPlayer.java", "ConstPlayer"))
        awn_values.update(integer_constants(JAVA_ROOT_AWN / "nro" / "skill" / "Skill.java", "Skill"))
        awn_values.update(integer_constants(JAVA_ROOT_AWN / "QuanLiBoss" / "BossID.java", "BossID"))
        awn_values.update(integer_constants(JAVA_ROOT_AWN / "QuanLiBoss" / "BossesData.java", "BossesData"))

    rest_constants = {
        "REST_1_S": 1, "REST_2_S": 2, "REST_5_S": 5, "REST_10_S": 10,
        "REST_20_S": 20, "REST_30_S": 30, "REST_1_M": 60, "REST_2_M": 120,
        "REST_5_M": 300, "REST_10_M": 600, "REST_15_M": 900, "REST_20_M": 1200,
        "REST_30_M": 1800, "REST_1_H": 3600, "REST_2_H": 7200, "REST_24_H": 86400,
    }
    src_values.update(rest_constants)
    awn_values.update(rest_constants)

    src_boss_ids = {
        key.removeprefix("BossID."): value
        for key, value in src_values.items()
        if key.startswith("BossID.")
    }
    awn_boss_ids = {
        key.removeprefix("BossID."): value
        for key, value in awn_values.items()
        if key.startswith("BossID.")
    }

    aliases = {
        "SUPPER_BROLY": "SUPER_BROLY",
        "SUPPER_BROLY_ZONE0": "SUPER_BROLY_ZONE_0",
        "SUPPER_BROLY_NEW": "SUPER_BROLY_NEW",
        "GOHAN_NHAT_NGUYET": "GOHAN_NN",
        "HaChiJack": "HATCHIYACK",
        "DrLyche": "DR_LYCHEE",
        "Darbula2": "DRABULA2",
        "Darbula3": "DRABULA3",
        "BLACKGOKU": "BLACK_GOKU",
        "ZAMAS": "ZAMASMAX",
        "THANZM2": "ZAMASZIN",
        "HoTongDuongTang": "DuongTangHoTong",
    }
    for k, v in aliases.items():
        if v in awn_boss_ids and k not in awn_boss_ids:
            awn_boss_ids[k] = awn_boss_ids[v]
        if v in src_boss_ids and k not in src_boss_ids:
            src_boss_ids[k] = src_boss_ids[v]

    # Strictly separate phases: Java gốc is canonical and NEVER overridden by AWN
    src_phases = extract_phases_from_file(JAVA_ROOT_SRC / "boss" / "BossesData.java", src_values)
    awn_phases = (
        extract_phases_from_file(JAVA_ROOT_AWN / "QuanLiBoss" / "BossesData.java", awn_values)
        if JAVA_ROOT_AWN.is_dir()
        else {}
    )

    boss_types = {
        "YARDART": "Yardart",
        "FINAL": "Final",
        "SKILLSUMMONED": "SkillSummoned",
        "BROLY": "Broly",
        "ANTROM": "AnTrom",
        "PLAYERAO": "PlayerClone",
        "PHOBAN": "Dungeon",
        "PHOBANDT": "RedRibbonDungeon",
        "PHOBANBDKB": "TreasureDungeon",
        "PHOBANCDRD": "SnakeWayDungeon",
        "PHOBANKGHD": "GasDungeon",
        "TRUNGTHU_EVENT": "MidAutumnEvent",
        "HALLOWEEN_EVENT": "HalloweenEvent",
        "CHRISTMAS_EVENT": "ChristmasEvent",
        "HUNGVUONG_EVENT": "HungVuongEvent",
        "TET_EVENT": "LunarNewYearEvent",
        "VU_LAN_EVENT": "VuLanEvent",
        "VALENTINE_EVENT": "ValentineEvent",
        "NOMAL": "Normal",
    }

    manifests_by_id: dict[int, Manifest] = {}

    # 1. Parse Java gốc manifests with src_boss_ids and src_phases (Authoritative baseline)
    src_roots = [
        (JAVA_ROOT_SRC, JAVA_ROOT_SRC / "boss" / "boss_manifest"),
        (JAVA_ROOT_SRC, JAVA_ROOT_SRC / "boss" / "bigboss_manifest"),
    ]
    src_manifests = parse_manifests_from_roots(src_roots, src_phases, src_values, src_boss_ids, boss_types)
    manifests_by_id.update(src_manifests)

    # 2. Parse AWN manifests with awn_boss_ids and awn_phases
    # When an AWN boss ID collides with Java gốc, remap to explicit custom range AWN_COLLISION_OFFSET + raw_id
    # so Java gốc is never overwritten and AWN data is kept distinctly.
    awn_manifests: dict[int, Manifest] = {}
    awn_collisions = 0
    if JAVA_ROOT_AWN.is_dir():
        awn_roots = [
            (JAVA_ROOT_AWN, JAVA_ROOT_AWN / "nro" / "boss"),
            (JAVA_ROOT_AWN, JAVA_ROOT_AWN / "QuanLiBoss"),
        ]
        raw_awn = parse_manifests_from_roots(awn_roots, awn_phases, awn_values, awn_boss_ids, boss_types)
        for raw_id, manifest in raw_awn.items():
            if raw_id in manifests_by_id:
                awn_collisions += 1
                remapped_id = AWN_COLLISION_OFFSET + raw_id
                manifest.legacy_id = remapped_id
                manifests_by_id[remapped_id] = manifest
                awn_manifests[remapped_id] = manifest
            else:
                manifests_by_id[raw_id] = manifest
                awn_manifests[raw_id] = manifest

        # 3. Add standalone phases from AWN that have an AWN BossID match
        for phase_key, phase in awn_phases.items():
            bid_key = phase_key
            if bid_key not in awn_boss_ids and bid_key in aliases:
                bid_key = aliases[bid_key]
            if bid_key not in awn_boss_ids and bid_key.upper() in awn_boss_ids:
                bid_key = bid_key.upper()
            if bid_key in awn_boss_ids:
                raw_lid = awn_boss_ids[bid_key]
                if raw_lid in src_manifests:
                    lid = AWN_COLLISION_OFFSET + raw_lid
                    source_prefix = "AWN.BossesData"
                else:
                    lid = raw_lid
                    source_prefix = "BossesData"
                if lid not in manifests_by_id:
                    manifests_by_id[lid] = Manifest(
                        source=f"{source_prefix}.{phase_key}",
                        legacy_id=lid,
                        boss_type="Default",
                        notify_disabled=False,
                        zone_01_spawn_disabled=False,
                        phases=[phase],
                    )

    manifests = list(manifests_by_id.values())
    rendered = render(manifests)
    phase_count = sum(len(item.phases) for item in manifests)

    # Diff summary
    awn_unique = len([m for m in manifests if m.legacy_id not in src_manifests])
    src_unique = len(src_manifests)

    print("================== BOSS IMPORT DIFF REPORT ==================")
    print(f"Total phases parsed: {len(src_phases) + len(awn_phases)} (AWN: {len(awn_phases)}, src_nro: {len(src_phases)})")
    print(f"Manifests from Java gốc: {len(src_manifests)}")
    print(f"Manifests from AWN classes: {len(awn_manifests)} ({awn_collisions} remapped from collisions)")
    print(f"Manifests unique to AWN: {awn_unique}")
    print(f"Manifests authoritative from Java gốc: {src_unique}")
    print(f"Total generated boss manifests: {len(manifests)} ({phase_count} phases)")
    print("=============================================================")

    if args.check:
        if not OUTPUT.is_file() or OUTPUT.read_text(encoding="utf-8") != rendered:
            raise SystemExit(
                "generated boss catalog is stale; run scripts/extract-boss-manifest.py"
            )
        print(
            f"boss manifest check passed: {len(manifests)} manifests, {phase_count} phases"
        )
        return

    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(rendered, encoding="utf-8", newline="\n")
    print(f"Generated {len(manifests)} boss manifests with {phase_count} phases written to {OUTPUT}")


if __name__ == "__main__":
    main()
