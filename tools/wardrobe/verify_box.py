"""Check the self-contained LINEA Box shot in Blender without saving changes."""

from statistics import median

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree


def require(condition, message):
    if not condition:
        raise ValueError(message)


def finger_distance(mesh, group, surface):
    """Use the skin over the distal phalanx, including the actual fingertip."""
    return min(surface.find_nearest(mesh.vertices[index].co)[3] for index in group)


def check_rest(frame, positions, previous, still_regions):
    """The right sleeve and opposite half of the torso are clear of the moving hand."""
    if frame == 1:
        return
    steps = np.linalg.norm(positions - previous, axis=1) * 1000
    if frame <= 3:
        require(steps[:4702].max() < 2, f"Waistband ejected the shirt on frame {frame}")
    if 9 <= frame <= 30 or frame >= 69:
        for region, mask in still_regions.items():
            rms = np.sqrt(np.mean(steps[mask] ** 2))
            require(rms < 0.10 and np.max(steps[mask]) < 0.8,
                    f"Flutter on {region} at frame {frame}, RMS {rms:.3f} mm")


def check_stretch(lengths):
    """Compare material paths on the same vertices, independent of unfolding and translation."""
    front, side, above = lengths[54] / lengths[34] - 1
    require(0.08 < front < 0.15 and 0 < side < 0.18, "Check elastic strain around grip")
    require(abs(above) < 0.5 * front, "Stretch propagated too far above the hem")
    require(lengths[34][0] < lengths[45][0] < lengths[54][0], "Abrupt stretch")
    require(np.allclose(lengths[96], lengths[20], rtol=0.01), "Permanent hem stretch")
    print(f"Box | front hem {lengths[34][0]:.1f} to {lengths[54][0]:.1f} mm "
          f"({front:.1%}), side {side:.1%}, above {above:.1%}")


def check_fit(frame, skin, cotton):
    """Measure air gaps along fixed torso sections, away from arms and hem hardware."""
    def gap(origin, direction):
        hits = [surface.ray_cast(Vector(origin), Vector(direction), 0.28)[0]
                for surface in (skin, cotton)]
        require(all(p is not None for p in hits), f"Missing section at {origin}, frame {frame}")
        return (hits[1] - hits[0]).length * 1000

    chest = [gap((x, -0.30, z), (0, 1, 0)) for z in (1.34, 1.38, 1.42)
             for x in (-0.10, -0.06, 0, 0.06, 0.10)]
    back = [gap((x, 0.30, z), (0, -1, 0)) for z in (1.32, 1.37, 1.42)
            for x in (-0.10, -0.06, 0.06, 0.10)]
    shoulders = [gap((x, 0.015, 1.62), (0, 0, -1))
                 for x in (-0.20, -0.16, -0.12, 0.12, 0.16, 0.20)]
    for label, values in (("chest", chest), ("back", back), ("shoulders", shoulders)):
        require(1 < median(values) < 15 and max(values) < 30,
                f"Check {label} fit at {frame}, median {median(values):.1f} mm")
    if frame != 54:
        waist = [gap((x, -0.30, 1.18), (0, 1, 0)) for x in (-0.06, 0, 0.06)]
        require(10 < median(waist) < 45, f"Check waist ease at {frame}")
    if frame == 20:
        print(f"Box | median gap in mm, chest {median(chest):.1f}, back {median(back):.1f}, "
              f"shoulders {median(shoulders):.1f}, waist {median(waist):.1f}")


def verify():
    scene = bpy.context.scene
    require(not bpy.data.libraries, "External Blender library")
    require(not any(im.source == "FILE" and im.filepath and not im.packed_file
                    for im in bpy.data.images), "Missing packed fabric texture")
    require((scene.frame_start, scene.frame_end, scene.render.fps) == (1, 96, 30),
            "Expected the full 96-frame shot at 30 fps")
    require(scene.camera.name.endswith("Fit") and
            any(o.type == "CAMERA" and o.name.endswith("Hem") for o in scene.objects),
            "Missing fit or hem camera")
    rig, = [o for o in scene.objects if o.type == "ARMATURE"]
    body, = [o for o in scene.objects if o.name.startswith("Ceramic")]
    cut, finish = sorted((o for o in scene.objects if o.name.startswith("M22")),
                         key=lambda o: o.name)
    shorts, = [o for o in scene.objects if o.name.startswith("M09") and o.name.endswith("01 Cut")]
    hardware = [o for o in scene.objects if o.name.startswith("M09") and o != shorts]
    require(len(hardware) == 2, "Missing Cargo trim or stitching")
    require([m.type for m in cut.modifiers] ==
            ["ARMATURE", "HOOK", "VERTEX_WEIGHT_MIX", "CLOTH", "SUBSURF", "SOLIDIFY"],
            "The grip must act on the cloth input before subdivision")
    armature, hook, mix, solver = cut.modifiers[:4]
    require(armature.object == rig and hook.object.parent == rig and
            hook.object.parent_type == "BONE" and hook.object.parent_bone == "Hand.L",
            "Grip detached from left hand")
    require(mix.vertex_group_a == solver.settings.vertex_group_mass == "Support" and
            mix.vertex_group_b == hook.vertex_group == "Hem pinch",
            "Pin group binding")
    require(solver.point_cache.is_baked and not solver.point_cache.use_disk_cache,
            "Open the original file with its embedded Cloth cache")
    collision = solver.collision_settings
    require(collision.use_collision and collision.use_self_collision and
            {body, shorts}.issubset(collision.collection.all_objects),
            "Missing collision surfaces")
    require(cut.data.uv_layers.get("Pattern") and
            cut.data.materials[0].node_tree.nodes.get("MONO  /  Tab"), "Missing editable fabric")
    samples = {}
    pads = []
    previous = None
    lengths = {}
    require(len(cut.data.vertices) == 6046, "Review the material paths for the changed pattern")
    paths = ((22, 33), (34, 45), (414, 425))
    edges = set(cut.data.edge_keys)
    for start, end in paths:
        require(all((i, i + 1) in edges for i in range(start, end)), "Broken material path")
    for frame in range(1, 97):
        scene.frame_set(frame)
        graph = bpy.context.evaluated_depsgraph_get()
        skin = body.evaluated_get(graph).data
        panel = cut.evaluated_get(graph).data
        coords = np.empty(len(panel.vertices) * 3, dtype=np.float32)
        panel.vertices.foreach_get("co", coords)
        positions = coords.reshape(-1, 3)[:6046]
        if frame == 1:
            ids = np.arange(len(positions))
            still_regions = {
                "right sleeve": (ids >= 4702) & (ids < 5374),
                "right torso": (ids < 4702) & (positions[:, 0] < 0),
            }
        check_rest(frame, positions, previous, still_regions)
        previous = positions
        if frame in (20, 34, 45, 54, 96):
            lengths[frame] = np.array([
                1000 * np.linalg.norm(np.diff(positions[a:b + 1], axis=0), axis=1).sum()
                for a, b in paths
            ])
        skin_surface = BVHTree.FromObject(body, graph)
        shorts_surface = BVHTree.FromObject(shorts, graph)
        fabric = BVHTree.FromObject(cut, graph)
        seam = BVHTree.FromObject(finish, graph)
        if frame in (1, 20, 54, 96):
            check_fit(frame, skin_surface, fabric)
        details = [BVHTree.FromObject(o, graph) for o in hardware]
        for name, surface in (("jersey", fabric), ("trim", seam)):
            require(not surface.overlap(skin_surface), f"{name} through skin at {frame}")
            require(not surface.overlap(shorts_surface), f"{name} through shorts at {frame}")
            require(not any(surface.overlap(t) for t in details),
                    f"{name} through belt or stitching at {frame}")
        require(not skin_surface.overlap(shorts_surface), f"Shorts through skin at {frame}")
        # These vertices are on the bound front hem, adjacent hem and opposite side.
        samples[frame] = tuple(panel.vertices[i].co.copy() for i in (82, 27, 12))
        if 34 <= frame <= 57:
            require(mix.mask_constant > 0.99 and hook.strength > 0.99, f"Lost grip at {frame}")
            if not pads:
                for name in ("Thumb_03.L", "Index_03.L"):
                    group = body.vertex_groups[name].index
                    ids = [v.index for v in skin.vertices
                           if any(g.group == group and g.weight > 0.4 for g in v.groups)]
                    require(ids, f"Missing skin weights for {name}")
                    pads.append(ids)
            for ids in pads:
                require(finger_distance(skin, ids, fabric) < 0.003, f"Open pinch at {frame}")
            require((hook.object.matrix_world.translation - samples[frame][0]).length < 0.006,
                    f"Hem slipped out of the hand at {frame}")
        if frame <= 28 or frame >= 68:
            require(hook.strength == 0 and mix.mask_constant == 0, f"Stuck grip at {frame}")

    check_stretch(lengths)
    displacement = [p - q for p, q in zip(samples[54], samples[34])]
    pull, near, far = displacement
    require(-0.092 < pull.y < -0.075 and 0.04 < pull.z < 0.055, "Unexpected pull direction")
    require(pull.length > near.length > 0.012 and far.length < 0.025, "Missing local drape")
    drift = (samples[96][0] - samples[20][0]).length
    require(drift < 0.008, "Hem failed to settle after release")
    require((hook.object.matrix_world.translation - samples[96][0]).length > 0.08,
            "Hand failed to move clear of hem")
    # Scrubbing directly to the peak also works after opening the baked file.
    scene.frame_set(54)
    graph = bpy.context.evaluated_depsgraph_get()
    apex = cut.evaluated_get(graph).data.vertices[82].co
    require((apex - samples[54][0]).length < 0.0001, "Cache lost on rewind")
    print(f"Box | 96 frames, 24 grip frames, travel {pull.length * 1000:.1f} mm, "
          f"adjacent {near.length * 1000:.1f} mm, opposite {far.length * 1000:.1f} mm, "
          f"residual {drift * 1000:.1f} mm")


if __name__ == "__main__":
    verify()
