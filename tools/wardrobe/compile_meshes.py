"""Compile the shipped LINEA libraries and optional ATLAS 04 pair into native studio meshes.

Run from the repository root with Blender in background mode. No baked frame
cache, Python drivers or Blender paths are required by the application.
"""

import argparse
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory

import bpy
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree
import numpy as np


ROOT = Path.cwd()
TARGET = ROOT / "assets/characters"


def canon(sex):
    data = (Path.cwd() / f"assets/characters/{sex}_canon.abcs").read_bytes()
    p = 0

    def get(fmt):
        nonlocal p
        a = struct.unpack_from("<" + fmt, data, p)
        p += struct.calcsize("<" + fmt)
        return a

    magic, ver, gender, nb, nm = get("4sIBII")
    assert magic == b"ABCS" and ver == 1
    for _ in range(nb):
        get(str(get("H")[0] + 159) + "x")
    for i in range(nm):
        get(str(get("H")[0]) + "x")
        layer, mat, _, _, nv, ni, nq, ns, nb = get("BBBBIIIII")
        xyz = np.frombuffer(data, dtype="<f4", count=nv * 18, offset=p).reshape(-1, 18)[
            :, :3
        ]
        p += 72 * nv
        ix = np.frombuffer(data, dtype="<u4", count=ni, offset=p).reshape(-1, 3)
        p += ni * 4
        quads = np.frombuffer(data, dtype="<u4", count=nq * 4, offset=p).reshape(-1, 4)
        p += nq * 16
        for j in range(ns):
            _, d, e = get("BII")
            p += (d + e) * 16
        p += nb * 16
        if mat == 7:
            return xyz, ix, quads
    raise ValueError(sex)


def field(items, name, width=1, dtype="<f4"):
    a = np.empty(len(items) * width, dtype=dtype)
    items.foreach_get(name, a)
    return a.reshape(-1, width) if width > 1 else a


def studio(x):
    return x[:, [0, 2, 1]] * np.array([1, 1, -1], dtype="f")


def packed(x, units=16384):
    v = np.rint(x * units)
    if not np.isfinite(v).all() or abs(v).max() > 32767:
        raise ValueError("Coordinate out of range")
    return np.ascontiguousarray(v, dtype="<i2").view("u1").reshape(len(x), -1)


def tree_for(x):
    _, ids = np.unique(x, axis=0, return_index=True)
    tree = KDTree(len(ids))
    for i in ids:
        tree.insert(x[i], int(i))
    tree.balance()
    return tree


def anchors(tree, xyz):
    near = np.array([[(i, d) for _, i, d in tree.find_n(p, 4)] for p in xyz])
    indices = near[:, :, 0].astype("<u2")
    distances = near[:, :, 1]
    weight = 1.0 / np.maximum(distances, 0.00001) ** 2
    weight /= weight.sum(1, keepdims=True)
    return indices, weight


def bind(ids, w):
    assert ids.min() >= 0 and ids.max() < 65536 and np.isfinite(w).all()
    return np.hstack(
        (ids.astype("<u2").view("u1"), np.clip(np.rint(w * 255), 0, 255).astype("u1"))
    )


def header(file, magic, x, q):
    file.write(struct.pack("<4sII", magic, len(x), len(q)))


def clothes(file, sex, x, q):
    bpy.ops.wm.open_mainfile(
        filepath=str(ROOT / f"assets/wardrobe/LINEA_{sex}.blend"),
        use_scripts=False,
        load_ui=False,
    )
    tree = tree_for(x)
    points = x[q]
    centres = points.mean(axis=1)
    normals = np.cross(points[:, 2] - points[:, 0], points[:, 3] - points[:, 1])
    normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1.0e-8)
    header(file, b"LNA1", x, q)
    for number in range(1, 39):
        code = sex[0].upper() + f"{number:02d}"
        items = sorted(
            (
                o
                for o in bpy.data.objects
                if o.name.startswith(code + " ") and o.type == "MESH"
            ),
            key=lambda o: o.name,
        )
        assert 1 <= len(items) <= 8
        file.write(struct.pack("<B", len(items)))
        hidden = np.zeros(len(q), bool)
        for part, o in enumerate(items):
            mesh = o.data
            xyz = studio(field(mesh.vertices, "co", 3))
            mesh.calc_loop_triangles()
            tri = field(mesh.loop_triangles, "vertices", 3, "i")
            loops = field(mesh.loops, "vertex_index", 1, "i")
            uv = np.zeros((len(xyz), 2), "f")
            if mesh.uv_layers.active:
                uv[loops] = field(mesh.uv_layers.active.uv, "vector", 2)
            mi = np.zeros(len(xyz), "u1")
            mi[tri.ravel()] = field(
                mesh.loop_triangles, "material_index", 1, "i"
            ).repeat(3)
            panel = o.name.endswith(("01 Cut", "03 Top"))
            if panel:
                bvh = BVHTree.FromPolygons(
                    xyz.tolist(), tri.tolist(), all_triangles=True
                )
                lo, hi = xyz.min(0) - 0.13, xyz.max(0) + 0.13
                for j in np.flatnonzero(((centres >= lo) & (centres <= hi)).all(1)):
                    _, normal, face, d = bvh.ray_cast(
                        centres[j] - normals[j] * 0.002, normals[j], 0.135
                    )
                    if face is not None and normal.dot(normals[j]) > 0.15:
                        hidden[j] = True
            # The original modifier refers to subdivided and solidified
            # points. Bind trims to the four nearest points of the mobile
            # control surface instead, before any runtime motion.
            parent = 0
            if mesh.attributes.get("loop_0"):
                parent = (
                    part
                    if o.name.endswith(("04 Top finish", "04 Braided cords"))
                    else 1
                )
            ids, w = anchors(
                tree_for(studio(field(items[parent - 1].data.vertices, "co", 3)))
                if parent
                else tree,
                xyz,
            )
            count = len(mesh.materials)
            assert len(xyz) < 65536 and 0 < count < 32 and np.isfinite(uv).all()
            file.write(struct.pack("<II3B", len(xyz), tri.size, parent, panel, count))
            file.write(
                np.array([m.diffuse_color[:3] for m in mesh.materials], "<f4").tobytes()
            )
            data = np.hstack(
                (
                    packed(xyz),
                    bind(ids, w),
                    np.rint(np.clip(uv, 0, 1) * 65535).astype("<u2").view("u1"),
                    mi[:, None],
                )
            )
            assert data.shape == (len(xyz), 23)
            file.write(data.tobytes())
            file.write(tri.astype("<u2").tobytes())
        file.write(np.packbits(hidden, bitorder="little").tobytes())
        print(code, len(items), int(hidden.sum()), file.tell(), flush=True)


def anatomy(file, sex, x, q):
    ob = bpy.data.objects[sex[0].upper() + " | Body_Canonical"]
    mesh = ob.data
    keys = mesh.shape_keys.key_blocks
    scale = ob.matrix_world.to_scale().x
    origin = np.array([0.0, ob.matrix_world.translation.z, 0.0], dtype="f")
    base = studio(field(keys[0].data, "co", 3)) * scale + origin
    shape = studio(field(keys["Anatomy • Adult"].data, "co", 3)) * scale + origin
    tree = tree_for(x)
    near = np.array([(i, d) for _, i, d in map(tree.find, base)])
    coord = np.array([tree.find(v)[1] for v in x])
    mapped = {tuple(sorted(a)): i for i, a in enumerate(coord[q])}
    faces = field(mesh.loops, "vertex_index", 1, "i").reshape(-1, 4)
    keep = np.ones(len(faces), bool)
    hidden = np.ones(len(q), bool)
    for i in np.flatnonzero((near[faces, 1] < 0.000003).all(1)):
        j = mapped.get(tuple(sorted(near[faces[i], 0].astype(int))))
        if j is not None:
            keep[i] = False
            hidden[j] = False
    # Keep the pelvis only. The facial and chest topology belongs to the editor.
    limit = 1.10 if sex == "female" else 1.19
    keep &= base[faces, 1].mean(1) < limit
    hidden &= x[q, 1].mean(1) < limit
    ids, local = np.unique(faces[keep].ravel(), return_inverse=True)
    local = local.reshape(-1, 4)
    print(
        sex,
        "patch",
        len(ids),
        len(local),
        hidden.sum(),
        base[ids].min(0),
        base[ids].max(0),
        flush=True,
    )
    assert len(ids) < 65536 and 0 < hidden.sum() < 1000
    # Preserve exact positions at shared boundaries. The deeper topology
    # follows the original surface, not a nearest point inside the new shape.
    anchor, w = anchors(tree, base[ids])
    exact = near[ids, 1] < 0.000003
    w[exact] = [1.0, 0.0, 0.0, 0.0]
    channels = (
        ["Perineum", "Shaft", "Scrotum.L", "Scrotum.R"]
        if sex == "male"
        else ["Perineum", "Vestibule", "External.L", "External.R"]
    )
    masks = np.stack(
        [
            field(mesh.attributes["ATLAS | " + label].data, "value")[ids]
            for label in channels
        ],
        axis=1,
    )
    flex = []
    for side in "LR":
        if sex == "male":
            pose = (
                studio(field(keys["ATLAS • Hip flex." + side].data, "co", 3)) * scale
                + origin
            )
            flex.append(packed((pose - base)[ids], 1000000))
        else:
            flex.append(np.zeros((len(ids), 6), "u1"))
    data = np.hstack(
        (packed(shape[ids]), bind(anchor, w), np.rint(masks * 255).astype("u1"), *flex)
    )
    header(file, b"ATL4", x, q)
    file.write(struct.pack("<II", len(ids), local.size // 4 * 6))
    file.write(data.tobytes())
    file.write(local[:, [0, 1, 2, 0, 2, 3]].astype("<u2").tobytes())
    file.write(np.packbits(hidden, bitorder="little").tobytes())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--atlas", type=Path)
    parser.add_argument("--linea", action="store_true")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    if not args.linea and not args.atlas:
        parser.error("Select --linea, --atlas PATH or both")
    if args.atlas and not args.atlas.is_file():
        parser.error(f"Missing ATLAS source file {args.atlas}")

    # Do not truncate the installed libraries if a Blender scene fails to load
    # or a late binding fails validation. Replace only complete streams.
    with TemporaryDirectory(dir=TARGET) as temporary:
        staging = Path(temporary)
        for sex in ["female", "male"]:
            x, _, q = canon(sex)
            if args.linea:
                with (staging / f"{sex}.linea").open("wb") as f:
                    clothes(f, sex, x, q)
            if args.atlas:
                bpy.ops.wm.open_mainfile(
                    filepath=str(args.atlas.resolve()), use_scripts=False, load_ui=False
                )
                with (staging / f"{sex}.atlas").open("wb") as f:
                    anatomy(f, sex, x, q)
        for stream in staging.iterdir():
            stream.replace(TARGET / stream.name)


if __name__ == "__main__":
    main()
