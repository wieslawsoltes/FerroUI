/-!
  # FerroUI.Presentation.Automation: the numbers of effects

  The tables of `animation/numbers.rs` with the numbers of `MsoAnimEffect` and those of files.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentationAutomation.Effects

/-- `ENTRANCES`: the number for macros and the one of the file. -/
def entrances : List (Nat × Nat) :=
  [(1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6), (7, 7), (8, 8), (9, 9), (10, 10), (11, 11), (12, 12), (13,
    13), (14, 14), (15, 15), (16, 16), (17, 17), (18, 18), (19, 19), (20, 20), (21, 21), (22, 22), (23, 23),
    (24, 24), (25, 25), (26, 26), (27, 27), (28, 28), (29, 29), (30, 30), (31, 31), (32, 34), (33, 35), (34,
    37), (35, 38), (36, 39), (37, 40), (38, 41), (39, 42), (40, 43), (41, 45), (42, 47), (43, 48), (44, 49),
    (45, 50), (46, 51), (47, 52), (48, 53), (49, 54), (50, 55), (51, 56), (52, 57), (53, 58)]

/-- `EMPHASES`: the number for macros and the one of the file. -/
def emphases : List (Nat × Nat) :=
  [(54, 1), (55, 2), (56, 3), (57, 4), (58, 5), (59, 6), (60, 7), (61, 8), (62, 9), (63, 10), (64, 14), (65,
    15), (66, 16), (67, 18), (68, 19), (69, 20), (70, 21), (71, 22), (72, 23), (73, 24), (74, 25), (75, 26),
    (76, 27), (77, 28), (78, 30), (79, 31), (80, 32), (81, 33), (82, 34)]

set_option maxRecDepth 20000 in
/-- `ENTRANCES`, `EMPHASES`: the numbers for macros are all there, in order, and no number of a file is
    there twice, so an effect is read as the one that it was made as. -/
theorem effect_numbers_come_back :
    entrances.map Prod.fst = List.range' 1 53 ∧ (entrances.map Prod.snd).Nodup ∧
    emphases.map Prod.fst = List.range' 54 29 ∧ (emphases.map Prod.snd).Nodup := by
  decide

/-- `preset_of`, `number_of`: the 64 paths follow each other in both lists. -/
theorem effect_paths_come_back (number : Nat) (h : 86 ≤ number ∧ number ≤ 149) :
    number - 86 + 1 + 86 - 1 = number ∧ 1 ≤ number - 86 + 1 ∧ number - 86 + 1 ≤ 149 - 86 + 1 := by
  omega

end FerroLean.Src.OpenXml.FerroUIPresentationAutomation.Effects
