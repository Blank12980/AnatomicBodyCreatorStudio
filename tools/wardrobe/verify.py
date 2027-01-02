"""Blender 5.3 acceptance checks for an opened LINEA library. Never save the test pose."""

from collections import Counter, defaultdict
from itertools import product
from pathlib import Path
from xml.etree import ElementTree

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree


def require(ok, message):
    if not ok:
        raise ValueError(message)


def points(obj, graph):
    mesh = obj.evaluated_get(graph).data
    positions = np.empty(len(mesh.vertices) * 3, dtype=np.float32)
    mesh.vertices.foreach_get("co", positions)
    require(np.isfinite(positions).all(), f"Invalid coordinates on {obj.name}")
    return positions.reshape(-1, 3)


def check_idle(frame, objects, previous):
    """Measure consecutive steps after initial settling, before the first torso turn."""
    if not 8 <= frame <= 12:
        return
    graph = bpy.context.evaluated_depsgraph_get()
    for obj in objects:
        cloth = next((m for m in obj.modifiers if m.type == "CLOTH"), None)
        if cloth is None:
            continue
        current = points(obj, graph)
        if obj in previous:
            steps = 1000 * np.linalg.norm(current - previous[obj], axis=1)
            rms = np.sqrt(np.mean(steps ** 2))
            # Cords are free to swing. A hanging hood also settles more slowly than a sleeve.
            limits = {"Support": (0.10, 0.45), "Neckline": (0.18, 0.8), "Eyelets": (0.70, 1.8)}
            average, peak = limits[cloth.settings.vertex_group_mass]
            require(rms < average and np.percentile(steps, 99) < peak,
                    f"Idle flutter on {obj.name}, frame {frame}, RMS {rms:.3f} mm")
        previous[obj] = current


def inspect_materials(obj, embroidery):
    mesh = obj.data
    require(len(mesh.materials) == 6, f"Material slots on {obj.name}")
    require(mesh.uv_layers.active.name == "Pattern", f"Missing pattern on {obj.name}")
    coords = np.empty(len(mesh.loops) * 2, dtype=np.float32)
    mesh.uv_layers.active.uv.foreach_get("vector", coords)
    require(np.isfinite(coords).all() and coords.min() >= 0 and coords.max() <= 1,
            f"Invalid UV on {obj.name}")
    if embroidery:
        for material in mesh.materials:
            require("Silk" in material.name, material.name)
            require(material.node_tree.nodes["Principled BSDF"].inputs["Sheen Weight"].default_value > 0,
                    f"Missing thread sheen on {obj.name}")
        return
    for material in list(mesh.materials)[:3]:
        nodes = material.node_tree.nodes
        image = nodes["01   /   Weave"].image
        require(image.packed_file and image.size[:] == (512, 512), material.name)
        image_node = nodes["02   /   Your image"]
        gain = nodes["03   /   Image amount"]
        mask = nodes["Panels only"]
        coverage = nodes["Ink coverage"]
        tint = nodes["00   /   Base color"]
        require(gain.inputs[0].default_value == 0 and gain.use_clamp, material.name)
        require(mask.attribute_name == "LINEA_Panel" and
                coverage.operation == gain.operation == "MULTIPLY", material.name)
        for source, target in [
            (image_node.outputs["Color"], tint.inputs[2]),
            (image_node.outputs["Alpha"], coverage.inputs[1]),
            (mask.outputs["Fac"], coverage.inputs[0]),
            (coverage.outputs[0], gain.inputs[1]),
            (gain.outputs[0], tint.inputs[0]),
        ]:
            require(target.is_linked and target.links[0].from_socket == source,
                    f"Disconnected print input on {material.name}")


def check_pattern(directory, code, cut, details, top=None):
    for suffix in ("", "-back", "-detail"):
        preview = directory / "catalog" / f"{code}{suffix}.webp"
        with preview.open("rb") as file:
            header = file.read(12)
        require(header[:4] == b"RIFF" and header[8:] == b"WEBP", f"Preview {preview}")
    pattern = directory / "patterns" / f"{code}.svg"
    require(pattern.stat().st_size < 1_000_000, f"Oversize pattern {pattern}")
    root = ElementTree.parse(pattern).getroot()
    require(root.get("viewBox") == "0 0 4096 4096" and root.findtext("{*}title").startswith(code),
            f"Wrong UV template {code}")
    strokes = {group.get("id") for group in root.findall("{*}g")
               if any(path.get("d") for path in group.findall("{*}path"))}
    mesh = cut.data
    panels = [mesh] if top is None else [mesh, top.data]
    expected = {m.materials[p.material_index].name.split()[-1] for m in panels for p in m.polygons}
    require(strokes == expected | {"Grid"}, f"Missing template guides on {code}")
    for part in panels:
        panel = part.attributes["LINEA_Panel"]
        require(panel.domain == "POINT" and all(v.value == 1 for v in panel.data), code)
    if top is not None:
        require(mesh.materials[:] == top.data.materials[:], f"Split fabric palette on {code}")
        require(max(item.vector.y for item in mesh.uv_layers.active.uv) < 0.5 <
                min(item.vector.y for item in top.data.uv_layers.active.uv), f"Overlapping UV on {code}")
    require(all("LINEA_Panel" not in o.data.attributes for o in details), f"Print on trim {code}")
    if 10 <= int(code[1:]) <= 15:
        coords = mesh.uv_layers.active.uv
        sides = set()
        for loop in mesh.loops:
            u, v = coords[loop.index].vector
            if v < 0.195:
                right = mesh.vertices[loop.vertex_index].co.x < 0
                require((u < 0.5) == right, f"Overlapping sole UV on {code}")
                sides.add(right)
        require(len(sides) == 2, f"Missing sole on {code}")


def check_target(obj, target):
    binding = obj.modifiers[0]
    require(binding.type == "NODES" and not binding.node_warnings[:], f"Trim {obj.name}")
    require(binding.properties.inputs["Socket_1"]["value"] == target, f"Target {obj.name}")


def check_panel(cut):
    cloth_mesh = cut.data
    tree = BVHTree.FromPolygons([v.co for v in cloth_mesh.vertices],
                                [p.vertices[:] for p in cloth_mesh.polygons])
    for a, b in tree.overlap(tree):
        require(set(cloth_mesh.polygons[a].vertices).intersection(cloth_mesh.polygons[b].vertices),
                f"Self-intersection on {cut.name}, faces {a}, {b}")


def check_box_clearance(prefix, body, jersey):
    """Measure the fitted Box at rest on the two canonical torso sizes."""
    height, width = (1, 1) if prefix == "M" else (1 / 1.083, 0.79)

    def gap(x, y, z, direction):
        start = Vector((x * width, y, z * height))
        hits = [tree.ray_cast(start, Vector(direction), 0.28)[0] for tree in (body, jersey)]
        require(all(p is not None for p in hits), f"Missing {prefix}22 section at {start}")
        return (hits[1] - hits[0]).length * 1000

    for side in (-1, 1):
        chest = [gap(x, 0.30 * side, z, (0, -side, 0))
                 for x in (-0.10, -0.06, 0, 0.06, 0.10) for z in (1.34, 1.38, 1.42)]
        require(2 < np.median(chest) < 20 and max(chest) < 32,
                f"Check {prefix}22 torso clearance on side {side}")
    shoulder = [gap(x, 0.015, 1.62, (0, 0, -1)) for x in (-0.20, -0.16, -0.12, 0.12, 0.16, 0.20)]
    waist = [gap(x, -0.30, 1.18, (0, 1, 0)) for x in (-0.06, 0, 0.06)]
    require(max(shoulder) < 15 and 12 < np.median(waist) < 45, f"Check {prefix}22 drape")


def check_plain_tee(cut):
    """Check the four openings, thin edge and opaque jersey on the relaxed cut."""
    mesh = cut.data
    shell, = [m for m in cut.modifiers if m.type == "SOLIDIFY"]
    require(0 < shell.thickness <= 0.0009, f"Heavy or missing jersey edge on {cut.name}")
    for material in mesh.materials[:3]:
        nodes = material.node_tree.nodes
        inputs = nodes["Principled BSDF"].inputs
        for name, value in (("Alpha", 1), ("Transmission Weight", 0)):
            require(not inputs[name].is_linked and inputs[name].default_value == value,
                    f"Sheer fabric on {material.name}")
        require(nodes["Relief"].inputs["Distance"].default_value < 0.00025,
                f"Coarse weave on {material.name}")

    rings = openings(cut)
    require(len(rings) == 4, f"Unexpected cutouts on {cut.name}")
    hem, left, right, neck = sorted(rings, key=lambda row: np.mean([v.z for v in row]))
    require(max(v.z for v in hem) - min(v.z for v in hem) < 0.025,
            f"Split or uneven hem on {cut.name}")
    require(min(v.x for v in left) * min(v.x for v in right) < 0, f"Sleeves on {cut.name}")
    front = min(neck, key=lambda v: v.y)
    limit = 1.49 if cut.name.startswith("M") else 1.375
    require(front.z > limit and max(v.z for v in neck) - min(v.z for v in neck) < 0.06,
            f"Low neckline on {cut.name}")
    return np.mean([v.z for v in hem])


def openings(cut):
    mesh = cut.data
    edges = Counter(edge for poly in mesh.polygons for edge in poly.edge_keys)
    boundary = defaultdict(set)
    for (a, b), count in edges.items():
        require(count <= 2, f"Non-manifold edge on {cut.name}")
        if count == 1:
            boundary[a].add(b)
            boundary[b].add(a)
    require(all(len(row) == 2 for row in boundary.values()), f"Broken seam on {cut.name}")
    rings = []
    while boundary:
        pending = {next(iter(boundary))}
        ring = []
        while pending:
            i = pending.pop()
            ring.append(mesh.vertices[i].co)
            pending.update(j for j in boundary.pop(i) if j in boundary)
        rings.append(ring)
    return rings


def check_inner(number, objects, rig, body):
    """Verify the waistband, leg openings and, on female sets, the separate bra or top."""
    if number >= 34:
        expected = ["01 Cut", "02 Finish"]
        if objects[0].name.startswith("F"):
            expected.extend(["03 Top", "04 Top finish"])
        require([obj.name.split("  /  ")[-1] for obj in objects] == expected,
                f"Incorrect underwear pieces on {objects[0].name}")
    for cut, trim in zip(objects[::2], objects[1::2]):
        check_panel(cut)
        check_target(trim, cut)
        rings = openings(cut)
        if number < 34:
            require(len(rings) == 1 and min(v.z for v in rings[0]) > 0.97, f"Open foot on {cut.name}")
            for side in (-1, 1):
                require(min(v.co.z for v in cut.data.vertices if side * v.co.x > 0) < 0.005,
                        f"Missing foot on {cut.name}")
        else:
            require(len(rings) == (3 if cut == objects[0] else 4), f"Open seam on {cut.name}")
        if number in (37, 38):
            for mat in cut.data.materials[:3]:
                dye, = [node for node in mat.node_tree.nodes if node.type == "GROUP"]
                color = dye.node_tree.nodes["Fabric color"].outputs[0].default_value[:3]
                require(max(color) < 0.025 if number == 37 else min(color) > 0.76,
                        f"Wrong base colour on {mat.name}")
            require(any(p.material_index == 4 for p in trim.data.polygons),
                    f"Missing stitching on {trim.name}")
            if cut == objects[0]:
                require(all(p.material_index != 5 for p in trim.data.polygons),
                        f"Unexpected hardware on {trim.name}")
                # The waistband sits farther inwards than the leg opening on a tapered hip.
                waist, = [ring for ring in rings if min(v.x for v in ring) < 0 < max(v.x for v in ring)]
                for side in (-1, 1):
                    leg, = [ring for ring in rings if min(side * v.x for v in ring) > 0]
                    upper = max(waist, key=lambda v: side * v.x)
                    lower = max(leg, key=lambda v: side * v.x)
                    require(upper.z - lower.z > 0.032, f"Narrow side panel on {cut.name}")
            else:
                require(any(p.material_index == 5 for p in trim.data.polygons),
                        f"Missing strap hardware on {trim.name}")
        armature, solver, subdiv, gauge = cut.modifiers
        require(armature.object == rig and solver.type == "CLOTH" and subdiv.type == "SUBSURF"
                and 0 < gauge.thickness < 0.0007, f"Wrong base layer stack on {cut.name}")
        settings = solver.settings
        require(settings.use_dynamic_mesh and settings.vertex_group_mass == "Support" and
                settings.vertex_group_structural_stiffness == "Elastic" and
                settings.tension_stiffness_max > settings.tension_stiffness, f"Elastic on {cut.name}")
        support = cut.vertex_groups["Support"]
        weights = [support.weight(v.index) for v in cut.data.vertices]
        require(0 < min(weights) < 0.8 and max(weights) == 1, f"Anchors on {cut.name}")
        cc = solver.collision_settings
        require(cc.use_collision and cc.use_self_collision and cc.collection and
                cc.collection.all_objects[:] == [body], f"Body contact on {cut.name}")


def check_oversize(number, objects, reference):
    """Check the physical pattern before subdivision and the common dye across materials."""
    cut, trim = objects[:2]
    check_panel(cut)
    cloth_mesh = cut.data
    # A missed shoulder projection used to create a 77 mm vertical spike in the seam.
    vertices = trim.data.vertices
    for edge in trim.data.edges:
        a, b = (vertices[i].co for i in edge.vertices)
        require(abs(a.z - b.z) < 0.05, f"Stretched stitching on {trim.name}, edge {edge.index}")

    # Compare cloth area at the same body size to exclude a simple recolour.
    def area(mesh):
        return sum(p.area for p in mesh.polygons)

    require(area(cloth_mesh) > area(reference.data), f"Check ease on {cut.name}")
    i = (number - 22) % 3
    shade = (1.0, 0.0018, 0.247)[i]
    dye = cloth_mesh.materials[0].node_tree.nodes["MONO  /  Tab"].node_tree
    require(dye.name.startswith(cut.name[:3]), f"Shared dye across styles on {cut.name}")
    rgb = dye.nodes["Fabric color"].outputs[0]
    require(rgb.is_linked and np.allclose(rgb.default_value[:], (shade, shade, shade, 1)),
            f"Wrong monochrome preset on {cut.name}")
    for obj in objects:
        require(obj.data.materials[:] == cloth_mesh.materials[:], f"Contrast trim on {obj.name}")
    for j, material in enumerate(cloth_mesh.materials):
        nodes = material.node_tree.nodes
        node = nodes["MONO  /  Tab"]
        color = (nodes["00   /   Base color"].inputs[1] if j < 3 else
                 nodes["Principled BSDF"].inputs["Base Color"])
        require(node.node_tree == dye and color.is_linked and color.links[0].from_node == node,
                f"Missing colour control on {material.name}")
        require(np.allclose(material.diffuse_color[:], rgb.default_value[:]),
                f"Wrong solid colour on {material.name}")
        if j < 3:
            nap = nodes["Nap relief"]
            require(nap.inputs["Height"].links[0].from_node == nodes["Staple fibres"] and
                    nodes["Relief"].inputs["Normal"].links[0].from_node == nap and
                    nodes["Principled BSDF"].inputs["Roughness"].links[0].from_node ==
                    nodes["Cotton roughness"], f"Missing cotton finish on {material.name}")


def check_hood(objects):
    shell = objects[0]
    hood, seams = objects[-2:]
    check_panel(hood)
    check_target(hood, shell)
    check_target(seams, hood)
    solver, = [modifier for modifier in hood.modifiers if modifier.type == "CLOTH"]
    require(solver.settings.vertex_group_mass == "Neckline" and solver.settings.use_dynamic_mesh,
            f"Missing neckline binding on {hood.name}")
    anchors = hood.vertex_groups["Neckline"]
    weights = [anchors.weight(vertex.index) for vertex in hood.data.vertices]
    require(min(weights) < 0.2 and max(weights) == 1, f"No free hood panel on {hood.name}")
    cc = solver.collision_settings
    require(cc.use_self_collision and cc.use_collision and cc.collection and
            cc.collection.objects[:] == [shell], f"Hood contact on {hood.name}")


def check_mono_motion(scene, layer, groups, pieces, body):
    for number in (22, 23, 24, 28, 29, 30):
        tee = number in (22, 23, 24)
        checkpoints = (6, 12, 20) if tee else (6, 12, 24, 36)
        scene.frame_set(1)
        for group in groups:
            group.exclude = int(group.name[1:3]) not in (number, 9)
        layer.update()
        graph = bpy.context.evaluated_depsgraph_get()
        objects = pieces[number]
        shell, trim = objects[:2]
        initial = {o: points(o, graph) for o in objects}
        previous = {}
        for frame in range(2, checkpoints[-1] + 1):
            scene.frame_set(frame)
            check_idle(frame, [*objects, *pieces[9]], previous)
            if frame not in checkpoints:
                continue
            graph = bpy.context.evaluated_depsgraph_get()
            surfaces = {o: BVHTree.FromObject(o, graph) for o in [body, *objects, *pieces[9]]}
            for obj in objects:
                movement = np.linalg.norm(points(obj, graph) - initial[obj], axis=1)
                require(0.0001 < movement.max() < 0.25, f"Movement on {obj.name}, frame {frame}")
                for other in [body, *pieces[9]]:
                    require(not surfaces[obj].overlap(surfaces[other]),
                            f"{obj.name} through {other.name}, frame {frame}")
            if tee:
                continue
            hood, seams = objects[-2:]
            for obj in (hood, seams):
                require(not surfaces[obj].overlap(surfaces[shell]),
                        f"{obj.name} through back, frame {frame}")
            if number in (28, 29):
                guide, braid = objects[2:4]
                check_cords(guide, surfaces[shell], surfaces[braid], graph, initial[guide])
                for obj in (trim, hood, seams):
                    require(not surfaces[braid].overlap(surfaces[obj]),
                            f"Cord through {obj.name}, frame {frame}")
        print(f"{shell.name} | fitting passed through frame {checkpoints[-1]}", flush=True)


def check_cords(guide, shell, cords, graph, initial):
    """Track each anchored end and its free end in the same local units."""
    current = points(guide, graph).reshape(2, -1, 2, 3).mean(axis=2)
    rest = initial.reshape(2, -1, 2, 3).mean(axis=2)
    movement = current - rest
    require((np.linalg.norm(movement[:, -1] - movement[:, 0], axis=1) > 0.001).all(),
            f"Drawcords locked to eyelets in {guide.name}")
    before = np.linalg.norm(np.diff(rest, axis=1), axis=2).sum(axis=1)
    now = np.linalg.norm(np.diff(current, axis=1), axis=2).sum(axis=1)
    require(np.allclose(now, before, rtol=0.02), f"Cord stretch in {guide.name}")
    require(not cords.overlap(shell), f"Cord through {guide.name}")


def check_inner_motion(scene, layer, groups, pieces, body):
    # The first layer collides only with the body, so these models can share a playback.
    scene.frame_set(1)
    for group in groups:
        group.exclude = int(group.name[1:3]) < 31
    layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    bottoms = [obj for number in range(31, 39) for obj in pieces[number][:2]]
    tops = [obj for number in range(34, 39) for obj in pieces[number][2:]]
    garments = bottoms + tops
    initial = {obj: points(obj, graph) for obj in garments}
    previous = {}
    for frame in range(1, 21):
        scene.frame_set(frame)
        check_idle(frame, garments, previous)
        if frame not in (1, 6, 12, 20):
            continue
        graph = bpy.context.evaluated_depsgraph_get()
        skin = BVHTree.FromObject(body, graph)
        surfaces = {obj: BVHTree.FromObject(obj, graph) for obj in garments}
        for top, bottom in product(tops, bottoms):
            require(not surfaces[top].overlap(surfaces[bottom]),
                    f"{top.name} through {bottom.name} at frame {frame}")
        for obj in garments:
            movement = np.linalg.norm(points(obj, graph) - initial[obj], axis=1)
            require(movement.max() < 0.08, f"Unstable base layer on {obj.name}, frame {frame}")
            if frame == 20:
                require(movement.max() > 0.001, f"Base layer detached on {obj.name}")
            require(not surfaces[obj].overlap(skin),
                    f"{obj.name} intersects the body at frame {frame}")
        print(f"Base layers | fitting passed through frame {frame}", flush=True)


def verify():
    scene = bpy.context.scene
    layer = bpy.context.view_layer
    path = Path(bpy.data.filepath)
    prefix = {"LINEA_female": "F", "LINEA_male": "M"}[path.stem]
    require(not bpy.data.libraries, "Library depends on other blend files")
    require(scene.frame_current == 1 and scene.frame_end == 120, "Unexpected timeline")
    rig, = [o for o in scene.objects if o.type == "ARMATURE"]
    require(len(rig.data.bones) == 85 and rig.animation_data.action, "ABCS rig")
    body, = [o for o in scene.objects if o.name.startswith("Ceramic")]
    require(any(m.type == "COLLISION" for m in body.modifiers), "Body collision disabled")
    groups = [c for folder in layer.layer_collection.children for c in folder.children
              if c.collection.asset_data]
    require(len(groups) == 38, "Expected 38 styles")
    default = {g.name[:3] for g in groups if not g.exclude}
    require(default == {f"{prefix}{i:02}" for i in [5, 8, 10, 14]}, "Initial outfit")
    for group in groups:
        group.exclude = False
    layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    skin = BVHTree.FromObject(body, graph)
    fitted = {}
    pieces = {}
    tops = [*range(1, 7), *range(16, 31)]
    for group in groups:
        pieces[int(group.name[1:3])] = sorted(group.collection.objects, key=lambda obj: obj.name)
    vertex_count = 0
    for group in groups:
        collection = group.collection
        number = int(collection.name[1:3])
        code = f"{prefix}{number:02}"
        require(collection.name.startswith(code), collection.name)
        require(collection.preview.is_image_custom, f"Asset preview {code}")
        objects = pieces[number]
        cords = number in (4, 5, 6, 28, 29)
        inner = number >= 31
        mono = 22 <= number <= 30
        hood = number in (28, 29, 30)
        has_top = number >= 34 and prefix == "F"
        expected_count = 2 + 2 * cords + int(number < 22) + 2 * hood + 2 * has_top
        require(len(objects) == expected_count,
                f"Missing detail pieces {code}")
        cut, finish = objects[:2]
        if mono:
            reference = (1, 19, 4)[(number - 22) // 3]
            check_oversize(number, objects, pieces[reference][0])
        if inner:
            check_inner(number, objects, rig, body)
            check_pattern(path.parent, code, cut, objects[1::2], objects[2] if has_top else None)
        else:
            check_pattern(path.parent, code, cut, objects[1:])
        for obj in objects:
            inspect_materials(obj, not mono and obj == objects[-1] and number in tops)
            vertex_count += len(obj.data.vertices)
            points(obj, graph)
        require(cut.modifiers[0].object == rig, f"Wrong armature on {code}")
        if hood:
            check_hood(objects)
        if cords or hood or number in range(7, 13):
            require(any(m.type == "COLLISION" and m.show_viewport and m.show_render
                        for m in cut.modifiers), f"Missing layer collider {code}")
            require(not cut.collision.use_culling, f"One-sided collision {code}")
        if number in range(10, 13):
            require(all(o.modifiers[0].object == rig for o in objects), f"Unbound footwear {code}")
            require(all(len(v.groups) == 1 and v.groups[0].weight == 1
                        for obj in objects for v in obj.data.vertices), code)
        elif not inner:
            cloth, = [m for m in cut.modifiers if m.type == "CLOTH"]
            require(cloth.settings.vertex_group_mass == "Support", f"Anchors {code}")
            cc = cloth.collision_settings
            require(cc.use_self_collision and cc.use_collision and cc.collection and
                    body in cc.collection.objects[:], f"Collision {code}")
            expected = {body}
            if number in tops:
                expected.update(pieces[i][0] for i in (7, 8, 9))
            elif number in (13, 14, 15):
                expected.update(pieces[i][0] for i in (10, 11, 12))
            colliders = {o for o in cc.collection.all_objects if any(
                m.type == "COLLISION" for m in o.modifiers)}
            require(colliders == expected, f"Layer contact {code}")
            check_target(finish, cut)
            if not mono:
                check_target(objects[-1], cut)
        if cords:
            guide, braid = objects[2:4]
            check_target(guide, cut)
            check_target(braid, guide)
            solver, = [m for m in guide.modifiers if m.type == "CLOTH"]
            require(solver.settings.vertex_group_mass == "Eyelets" and guide.hide_render,
                    f"Cord guide {code}")
            require(solver.collision_settings.use_collision and
                    solver.collision_settings.collection and
                    solver.collision_settings.collection.objects[:] == [cut], f"Cord contact {code}")
        fitted[number] = [BVHTree.FromObject(o, graph) for o in objects]
        if number == 22:
            check_box_clearance(prefix, skin, fitted[number][0])
        if hood:
            for surface in fitted[number][-2:]:
                require(not surface.overlap(fitted[number][0]), f"Hood through back on {code}")
        if cords:
            require(not fitted[number][3].overlap(fitted[number][0]), f"Cord through {code}")
            require(not fitted[number][3].overlap(fitted[number][1]), f"Cord through trim {code}")
        for mesh in fitted[number]:
            require(not mesh.overlap(skin), f"{code} intersects the body at rest")
    require(sorted(fitted) == list(range(1, 39)), "Invalid garment numbers")
    for black, white in zip(pieces[37][::2], pieces[38][::2], strict=True):
        require(np.array_equal(points(black, graph), points(white, graph)),
                f"Noir and Neige cuts differ on {prefix}")
    box, drift, square = [check_plain_tee(pieces[i][0]) for i in (22, 23, 24)]
    require(drift + 0.03 < box < square - 0.04, f"Indistinguishable Mono lengths on {prefix}")
    pairs = list(product(tops, range(7, 10)))
    pairs.extend(product(range(10, 13), range(13, 16)))
    pairs.extend(product(range(31, 39), (7, 8, 9, 22)))
    pairs.extend(product(range(31, 34), (10, 11, 12)))
    for a, b in pairs:
        for left, right in product(fitted[a], fitted[b]):
            require(not left.overlap(right), f"{prefix}{a:02} intersects {prefix}{b:02}")
    print(f"{prefix} | {len(groups)} assets, {vertex_count} vertices, {len(pairs)} pairs at rest", flush=True)

    check_inner_motion(scene, layer, groups, pieces, body)
    scene.frame_set(1)
    for group in groups:
        group.exclude = group.name[:3] not in default
    layer.update()
    worn = [o for o in layer.objects if o.type == "MESH" and o != body]
    require(len(worn) == 14, "Four detailed items in fitting")
    graph = bpy.context.evaluated_depsgraph_get()
    initial = {o.name: points(o, graph) for o in worn}
    previous = {}
    for frame in range(2, 121):
        scene.frame_set(frame)
        check_idle(frame, worn, previous)
        if frame not in (6, 12, 24, 36, 60, 84, 108, 120):
            continue
        graph = bpy.context.evaluated_depsgraph_get()
        skin = BVHTree.FromObject(body, graph)
        surfaces = {obj: BVHTree.FromObject(obj, graph) for obj in worn}
        for a, b in [(5, 8), (10, 14)]:
            for left, right in product(pieces[a], pieces[b]):
                require(not surfaces[left].overlap(surfaces[right]),
                        f"{left.name} through {right.name} at frame {frame}")
        shell, trim, guide, braid, _ = pieces[5]
        check_cords(guide, surfaces[shell], surfaces[braid], graph, initial[guide.name])
        require(not surfaces[trim].overlap(surfaces[braid]), f"Cord through trim at frame {frame}")
        for obj in worn:
            p = points(obj, graph)
            delta = np.linalg.norm(p - initial[obj.name], axis=1).max()
            require(delta < 0.25, f"Simulation unstable on {obj.name}, frame {frame}")
            if frame == 6 and obj.name[1:3] != "10":
                require(delta > 0.0001, f"No cloth response on {obj.name}")
            if frame == 36:
                require(delta > 0.002, f"No pose response on {obj.name}")
            if obj.name[1:3] == "10":
                rest = initial[obj.name]
                for side in (-1, 1):
                    mask = rest[:, 0] * side > 0
                    before, after = rest[mask], p[mask]
                    lengths = np.linalg.norm(before - before[0], axis=1)
                    moved = np.linalg.norm(after - after[0], axis=1)
                    require(np.allclose(lengths, moved, atol=1e-6), f"Boot flex on {obj.name}")
            require(not surfaces[obj].overlap(skin),
                    f"{obj.name} intersects the body at frame {frame}")
    print(f"{prefix} | fitting passed through frame 120", flush=True)
    check_mono_motion(scene, layer, groups, pieces, body)


if __name__ == "__main__":
    verify()
