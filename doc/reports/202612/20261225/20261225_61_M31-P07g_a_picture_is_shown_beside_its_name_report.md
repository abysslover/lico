# M31-P07g Report: A picture is shown beside its name

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P07g plan](../../../plans/202612/20261225/20261225_60_M31-P07g_a_picture_is_shown_beside_its_name_plan.md) (1.0.0)
- Branch: `phase/M31-P07g-a-picture-is-shown-beside-its-name`
- Verdict: pending (the owner's try)

## What a person sees

With the pointer on the path of a PNG or a JPEG in a conversation the picture stands under the path (or over it), with its size, and goes when the pointer leaves. A left click on the path opens a menu: Copy path, Open with default app, Show in folder.

## The change

- `components/screen/src/fit.rs`: `view`. `src/host/gui/src/gui/imagepeek.rs`: the popup and the menu; `filelink.rs`, `chatmenu.rs`: their places.

## Test

`tests/test_image_peek_window.py` in a real window, one unit test of `view` and one of the popup's place.

The first gate of this change, 1,075 tests in 215 files: 4 failed, in two files. The new test was not in the map of tests (two, repaired); two tests of the test tools failed for their surroundings and are repaired in M31-P07h. The gate that passed is the one of M31-P07h, which holds this change.

## Left

- Not drawn: progressive JPEG, WebP, GIF, BMP, TIFF, SVG.
