import runpy
import unittest
from pathlib import Path


GENERATOR = runpy.run_path(str(Path(__file__).with_name("extract-boss-manifest.py")))
VALUES = {"Skill.DEMON": 3, "Skill.KAMEJOKO": 1}


class BossSkillMatrixTests(unittest.TestCase):
    def test_cast_wrapped_static_array_keeps_level_default(self):
        arrays = {"FULL_DEMON": [[3, 1], [3, 2]]}
        resolved = GENERATOR["resolve_skill_matrix"](
            "(int[][]) (Util.addArray(FULL_DEMON))", VALUES, arrays
        )
        self.assertEqual(resolved, [[3, 1], [3, 2]])

    def test_add_array_preserves_order_and_explicit_zero_override(self):
        arrays = {"FULL_DEMON": [[3, 1], [3, 2]]}
        resolved = GENERATOR["resolve_skill_matrix"](
            "(int [] []) utils.Util.addArray(FULL_DEMON, new int[][] {{Skill.KAMEJOKO, 7, 0}})",
            VALUES,
            arrays,
        )
        self.assertEqual(resolved, [[3, 1], [3, 2], [1, 7, 0]])

    def test_static_fields_are_available_to_inline_boss_data(self):
        source = "private static final int[][] FULL_DEMON = {{Skill.DEMON, 1}, {Skill.DEMON, 2}};"
        arrays = GENERATOR["extract_skill_arrays"](source, VALUES)
        self.assertEqual(arrays, {"FULL_DEMON": [[3, 1], [3, 2]]})

    def test_unresolved_named_array_is_not_silently_empty(self):
        with self.assertRaises(ValueError):
            GENERATOR["resolve_skill_matrix"]("MISSING_SKILLS", VALUES, {})


SKILL_GENERATOR_SOURCE = """
private static int[][] generateSkills(int... skillIds) {
    int[][] skills = new int[skillIds.length * 7][3];
    int index = 0;
    for (int skillId : skillIds) {
        for (int level = 1; level <= 7; level++) {
            skills[index++] = new int[]{skillId, level, 800};
        }
    }
    return skills;
}
"""


class BossSkillGeneratorTests(unittest.TestCase):
    def test_original_helper_preserves_levels_order_and_duplicates(self):
        generators = GENERATOR["extract_skill_generators"](SKILL_GENERATOR_SOURCE, VALUES)
        result = GENERATOR["resolve_skill_matrix"](
            "generateSkills(Skill.DEMON, Skill.KAMEJOKO, Skill.DEMON)", VALUES, {}, generators
        )
        self.assertEqual(result, [
            [template, point, 800] for template in (3, 1, 3) for point in range(1, 8)
        ])

    def test_bounds_and_explicit_zero_cooldown_are_not_hard_coded(self):
        source = SKILL_GENERATOR_SOURCE.replace("length * 7", "length * 3")
        source = source.replace("level = 1", "level = 2").replace("level <= 7", "level <= 4")
        source = source.replace("level, 800", "level, COOLDOWN_MS")
        values = {**VALUES, "COOLDOWN_MS": 0}
        generators = GENERATOR["extract_skill_generators"](source, values)
        result = GENERATOR["resolve_skill_matrix"](
            "(int[][]) (Util.addArray(generateSkills(Skill.DEMON), new int[][] {{Skill.KAMEJOKO, 1, 51}}))",
            values, {}, generators,
        )
        self.assertEqual(result, [[3, 2, 0], [3, 3, 0], [3, 4, 0], [1, 1, 51]])

    def test_empty_parameters_match_zero_length_java_matrix(self):
        generators = GENERATOR["extract_skill_generators"](SKILL_GENERATOR_SOURCE, VALUES)
        self.assertEqual(GENERATOR["resolve_skill_matrix"]("generateSkills()", VALUES, {}, generators), [])

    def test_local_variable_names_do_not_define_generator_behavior(self):
        source = SKILL_GENERATOR_SOURCE.replace("skillIds", "templates").replace("skillId", "template")
        source = source.replace("skills", "matrix").replace("index", "cursor").replace("level", "point")
        generators = GENERATOR["extract_skill_generators"](source, VALUES)
        result = GENERATOR["resolve_skill_matrix"]("generateSkills(Skill.DEMON)", VALUES, {}, generators)
        self.assertEqual(result, [[3, point, 800] for point in range(1, 8)])

    def test_changed_body_is_not_assumed_to_be_the_same_helper(self):
        source = SKILL_GENERATOR_SOURCE.replace("return skills;", "skills[0][2] = 900; return skills;")
        generators = GENERATOR["extract_skill_generators"](source, VALUES)
        self.assertEqual(generators, {})
        with self.assertRaises(ValueError):
            GENERATOR["resolve_skill_matrix"]("generateSkills(Skill.DEMON)", VALUES, {}, generators)

    def test_capacity_mismatch_is_not_silently_truncated(self):
        source = SKILL_GENERATOR_SOURCE.replace("length * 7", "length * 8")
        self.assertEqual(GENERATOR["extract_skill_generators"](source, VALUES), {})

    def test_unknown_helper_cannot_masquerade_as_its_literal_argument(self):
        with self.assertRaises(ValueError):
            GENERATOR["resolve_skill_matrix"](
                "mutateRows(new int[][] {{Skill.DEMON, 1, 800}})", VALUES, {}, {}
            )


if __name__ == "__main__":
    unittest.main()
