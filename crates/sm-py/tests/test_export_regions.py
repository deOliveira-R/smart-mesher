"""`session.export(..., options: {regions: ...})` from a script equals `Session.export(regions=...)` (H5-LANG).

Runs the W4 regions lattice (`tools/w4_regions.smesh`, 117 regions after the lattice/ring/sector split).
"""

from __future__ import annotations

import pathlib

import pytest

import smartmesh as sm
from conftest import CRATE

SPLIT = ["lattice", "ring", "sector"]


def test_script_export_with_the_split_equals_the_python_export(s: sm.Session, tmp_path: pathlib.Path) -> None:
    model = (CRATE.parents[1] / "tools" / "w4_regions.smesh").read_text()
    via_script = tmp_path / "script.smsh"
    via_api = tmp_path / "api.smsh"
    s.run_script(model + f'\nsession.export("{via_script.as_posix()}", options: {{regions: {{split: ["lattice", "ring", "sector"]}}}})\n')
    s.export(via_api, regions=SPLIT)
    a, b = via_script.read_bytes(), via_api.read_bytes()
    assert a == b, "the script and the Python API write the same bytes"
    assert a.count(b"region/") == 117, "the pinned region count of the w4_regions lattice"


def test_script_export_rejects_an_invalid_option_key_like_the_api(cube: sm.Session, tmp_path: pathlib.Path) -> None:
    with pytest.raises(sm.SmartMeshError) as api:
        cube.export(tmp_path / "x.smsh", options={"bogus": 1})
    with pytest.raises(sm.SmartMeshError) as script:
        cube.run_script(f'session.export("{(tmp_path / "y.smsh").as_posix()}", options: {{bogus: 1}})')
    assert "unknown `smsh` option `bogus`" in str(api.value)
    assert str(api.value).split("] ")[-1] in str(script.value)
