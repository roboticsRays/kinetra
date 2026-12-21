# Ручные наблюдения по версиям Preview 5

Сводка R5–R53. Для каждой команды и масштаба указана последняя версия, в которой записано действие. Ссылка ведёт к результату, включая отказы и дефекты. Прочерк означает отсутствие наблюдения. Данные разных версий нельзя использовать как подтверждение работы одной сборки.

[Проверка только R53](view3d-manual-r53.md) · [Ограничения реализации](view3d-matrix.md)

За все версии отмечено 441 из 894 сочетаний. В последней версии отмечено 12 из 894.

| Масштабы с наблюдениями | Команд |
|---|---:|
| Ни одного | 133 |
| Один | 23 |
| Два | 8 |
| Все три | 134 |

| Команда | 100 % | 150 % | 200 % |
|---|---|---|---|
| `view.save` | — | [R28 · B](view3d-check-r28.md#b) | — |
| `view.plane_size` | [R25 · B](view3d-check-r25.md#b) | [R25 · B](view3d-check-r25.md#b) | [R25 · B](view3d-check-r25.md#b) |
| `view.rename` | — | — | — |
| `view.delete` | — | — | — |
| `view.set_home` | — | [R29 · C](view3d-check-r29.md#c) | — |
| `view.reset_home` | — | [R29 · C](view3d-check-r29.md#c) | — |
| `view.list` | [R28 · B](view3d-check-r28.md#b) | [R29 · C](view3d-check-r29.md#c) | [R28 · B](view3d-check-r28.md#b) |
| `view.apply` | [R28 · B](view3d-check-r28.md#b) | [R28 · B](view3d-check-r28.md#b) | [R28 · B](view3d-check-r28.md#b) |
| `view.frame` | — | — | — |
| `view.status_details` | [R34 · A](view3d-check-r34.md#a) | [R34 · A](view3d-check-r34.md#a) | [R34 · A](view3d-check-r34.md#a) |
| `view.status_items` | [R34 · A](view3d-check-r34.md#a) | [R34 · A](view3d-check-r34.md#a) | [R34 · A](view3d-check-r34.md#a) |
| `view.browser` | [R51 · C](view3d-check-r51.md#c) | [R51 · C](view3d-check-r51.md#c) | [R51 · C](view3d-check-r51.md#c) |
| `view.timeline` | [R35 · A](view3d-check-r35.md#a) | [R35 · A](view3d-check-r35.md#a) | [R35 · A](view3d-check-r35.md#a) |
| `view.fit` | [R33 · B](view3d-check-r33.md#b) | [R33 · A](view3d-check-r33.md#a) | [R33 · B](view3d-check-r33.md#b) |
| `view.home` | — | [R29 · C](view3d-check-r29.md#c) | [R25 · B](view3d-check-r25.md#b) |
| `view.level` | — | — | — |
| `view.tool` | — | — | — |
| `view.tool.zoom` | — | — | — |
| `view.pan_mode` | — | — | — |
| `view.orbit_mode` | — | — | — |
| `view.zoom_mode` | — | — | — |
| `view.spin` | — | — | — |
| `view.visual_style` | [R53 · A](view3d-check-r53.md#a) | [R53 · A](view3d-check-r53.md#a) | [R53 · A](view3d-check-r53.md#a) |
| `view.grid` | [R51 · C](view3d-check-r51.md#c) | [R51 · C](view3d-check-r51.md#c) | [R51 · C](view3d-check-r51.md#c) |
| `view.ground_shadow` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.navigation_bar` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.review` | [R53 · B](view3d-check-r53.md#b) | [R53 · B](view3d-check-r53.md#b) | — |
| `view.navigator` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.ribbon_tabs_only` | — | — | — |
| `view.parts_library` | — | — | — |
| `view.toolbar_reset_all` | — | — | — |
| `view.render_focus` | — | — | — |
| `view.render_frame` | — | — | — |
| `view.render_browser` | — | — | — |
| `view.render_inspector` | — | — | — |
| `view.render_live` | — | — | — |
| `view.render_select` | — | — | — |
| `view.render_stage` | — | — | — |
| `view.shots_strip` | — | — | — |
| `view.render_dock` | — | — | — |
| `view.layout` | — | — | — |
| `view.history_layout` | [R25 · A](view3d-check-r25.md#a) | [R33 · A](view3d-check-r33.md#a) | [R25 · A](view3d-check-r25.md#a) |
| `view.graphics_preset` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.ambient_occlusion` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.isolate_others` | — | — | — |
| `view.origin_axes_across_view` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.perspective` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.scale_bar` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.angle_readout` | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) | [R52 · C](view3d-check-r52.md#c) |
| `view.navigate` | [R32 · B](view3d-check-r32.md#b) | [R32 · B](view3d-check-r32.md#b) | [R32 · B](view3d-check-r32.md#b) |
| `view.normal_to` | [R25 · B](view3d-check-r25.md#b) | [R29 · C](view3d-check-r29.md#c) | [R26 · B](view3d-check-r26.md#b) |
| `view.front` | [R33 · B](view3d-check-r33.md#b) | [R33 · A](view3d-check-r33.md#a) | [R33 · B](view3d-check-r33.md#b) |
| `view.back` | [R26 · A](view3d-check-r26.md#a) | [R7 · B](view3d-check-r7.md#b) | [R8 · C](view3d-check-r8.md#c) |
| `view.left` | [R7 · B](view3d-check-r7.md#b) | [R27 · A](view3d-check-r27.md#a) | [R26 · A](view3d-check-r26.md#a) |
| `view.right` | [R7 · C](view3d-check-r7.md#c) | [R7 · C](view3d-check-r7.md#c) | [R23 · A](view3d-check-r23.md#a) |
| `view.top` | [R32 · B](view3d-check-r32.md#b) | [R33 · A](view3d-check-r33.md#a) | [R32 · B](view3d-check-r32.md#b) |
| `view.bottom` | [R23 · A](view3d-check-r23.md#a) | [R20 · B](view3d-check-r20.md#b) | [R10 · C](view3d-check-r10.md#c) |
| `view.isometric` | [R32 · B](view3d-check-r32.md#b) | [R32 · B](view3d-check-r32.md#b) | [R32 · B](view3d-check-r32.md#b) |
| `view.next_tab` | [R30 · A](view3d-check-r30.md#a) | [R30 · A](view3d-check-r30.md#a) | [R30 · A](view3d-check-r30.md#a) |
| `view.previous_tab` | [R30 · A](view3d-check-r30.md#a) | [R30 · A](view3d-check-r30.md#a) | [R30 · A](view3d-check-r30.md#a) |
| `view.set_compass` | — | — | — |
| `view.pick` | [R30 · B](view3d-check-r30.md#b) | [R30 · B](view3d-check-r30.md#b) | [R30 · B](view3d-check-r30.md#b) |
| `select.set` | [R53 · A](view3d-check-r53.md#a) | [R53 · A](view3d-check-r53.md#a) | [R53 · A](view3d-check-r53.md#a) |
| `select.filter` | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) |
| `select.boundary` | [R8 · A](view3d-check-r8.md#a) | [R8 · A](view3d-check-r8.md#a) | [R8 · A](view3d-check-r8.md#a) |
| `select.clear` | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) |
| `select.invert` | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) |
| `select.same_look` | [R52 · B](view3d-check-r52.md#b) | [R52 · B](view3d-check-r52.md#b) | [R52 · B](view3d-check-r52.md#b) |
| `select.sharp_edges` | [R10 · B](view3d-check-r10.md#b) | [R10 · B](view3d-check-r10.md#b) | [R10 · B](view3d-check-r10.md#b) |
| `select.edge_loop` | — | — | — |
| `select.all` | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) |
| `select.mode` | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) |
| `select.parallel_edges` | — | — | — |
| `selection.delete` | [R22 · B](view3d-check-r22.md#b) | [R22 · B](view3d-check-r22.md#b) | [R22 · B](view3d-check-r22.md#b) |
| `selection.get` | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) |
| `named_selection.save` | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) |
| `named_selection.apply` | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) |
| `named_selection.update` | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) |
| `named_selection.rename` | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) |
| `named_selection.delete` | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) | [R51 · A](view3d-check-r51.md#a) |
| `named_selection.list` | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) | [R52 · A](view3d-check-r52.md#a) |
| `solid.extrude` | [R47 · B](view3d-check-r47.md#b) | [R47 · A](view3d-check-r47.md#a) | [R47 · C](view3d-check-r47.md#c) |
| `solid.revolve` | — | — | — |
| `solid.sweep` | — | — | [R15 · D](view3d-check-r15.md#d) |
| `solid.loft` | [R15 · C](view3d-check-r15.md#c) | — | — |
| `solid.box` | [R42 · B](view3d-check-r42.md#b) | [R42 · A](view3d-check-r42.md#a) | [R42 · C](view3d-check-r42.md#c) |
| `solid.cylinder` | — | — | — |
| `solid.sphere` | — | — | — |
| `solid.torus` | — | — | — |
| `solid.wedge` | — | — | — |
| `solid.cone` | — | — | — |
| `solid.fillet` | — | — | — |
| `solid.chamfer` | [R10 · B](view3d-check-r10.md#b) | [R10 · B](view3d-check-r10.md#b) | [R10 · B](view3d-check-r10.md#b) |
| `solid.combine` | — | — | — |
| `solid.finger_joint` | — | [R19 · D](view3d-check-r19.md#d) | — |
| `solid.pattern.rectangular` | — | — | — |
| `solid.pattern.circular` | — | — | — |
| `solid.pattern.path` | [R21 · B](view3d-check-r21.md#b) | [R21 · B](view3d-check-r21.md#b) | [R21 · B](view3d-check-r21.md#b) |
| `solid.mirror` | — | — | — |
| `solid.hole` | — | — | — |
| `solid.pipe` | [R16 · A](view3d-check-r16.md#a) | [R16 · A](view3d-check-r16.md#a) | [R16 · A](view3d-check-r16.md#a) |
| `solid.bounding_solid` | [R20 · C](view3d-check-r20.md#c) | [R19 · D](view3d-check-r19.md#d) | — |
| `solid.scale` | — | — | — |
| `solid.offset_face` | — | — | — |
| `solid.transform_face` | — | — | — |
| `solid.thread` | — | — | — |
| `solid.shell` | — | — | — |
| `solid.draft` | — | — | — |
| `solid.split_face` | — | — | — |
| `solid.split_body` | [R38 · A](view3d-check-r38.md#a) | [R38 · A](view3d-check-r38.md#a) | [R38 · A](view3d-check-r38.md#a) |
| `solid.press_pull` | — | — | — |
| `solid.move` | [R26 · A](view3d-check-r26.md#a) | — | — |
| `solid.dogbone` | — | — | — |
| `solid.vertex_chamfer` | — | — | — |
| `solid.boundary_fill` | [R21 · A](view3d-check-r21.md#a) | [R21 · A](view3d-check-r21.md#a) | [R21 · A](view3d-check-r21.md#a) |
| `solid.coil` | — | — | — |
| `solid.rib` | — | — | — |
| `solid.web` | — | — | — |
| `solid.emboss` | — | — | — |
| `solid.dome` | — | — | — |
| `solid.replace_face` | — | — | — |
| `solid.align` | — | — | — |
| `solid.remove` | — | — | — |
| `solid.cam` | — | — | — |
| `solid.cell_grid` | — | — | — |
| `solid.tab_slot` | — | [R19 · D](view3d-check-r19.md#d) | — |
| `solid.loft.handles` | [R19 · A](view3d-check-r19.md#a) | [R19 · A](view3d-check-r19.md#a) | [R19 · A](view3d-check-r19.md#a) |
| `inspect.curvature_comb` | [R17 · B](view3d-check-r17.md#b) | [R17 · B](view3d-check-r17.md#b) | [R17 · B](view3d-check-r17.md#b) |
| `inspect.minimum_radius` | — | — | — |
| `inspect.isocurve` | [R17 · B](view3d-check-r17.md#b) | [R17 · B](view3d-check-r17.md#b) | [R17 · B](view3d-check-r17.md#b) |
| `inspect.center_of_mass` | — | — | — |
| `inspect.zebra` | [R16 · B](view3d-check-r16.md#b) | [R34 · B](view3d-check-r34.md#b) | [R16 · B](view3d-check-r16.md#b) |
| `inspect.draft` | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) |
| `inspect.overhang` | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) |
| `inspect.overhang.report` | — | — | — |
| `inspect.environment_map` | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) |
| `inspect.accessibility` | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) |
| `inspect.curvature_map` | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) | [R16 · B](view3d-check-r16.md#b) |
| `inspect.thickness` | [R17 · A](view3d-check-r17.md#a) | [R18 · D](view3d-check-r18.md#d) | [R17 · A](view3d-check-r17.md#a) |
| `inspect.analysis` | [R17 · A](view3d-check-r17.md#a) | [R18 · D](view3d-check-r18.md#d) | [R17 · A](view3d-check-r17.md#a) |
| `inspect.continuity` | [R34 · A](view3d-check-r34.md#a) | [R34 · A](view3d-check-r34.md#a) | [R34 · A](view3d-check-r34.md#a) |
| `inspect.control_net_check` | — | — | — |
| `inspect.control_net` | [R17 · B](view3d-check-r17.md#b) | [R34 · B](view3d-check-r34.md#b) | [R17 · B](view3d-check-r17.md#b) |
| `inspect.where_used` | [R13 · A](view3d-check-r13.md#a) | [R13 · A](view3d-check-r13.md#a) | [R13 · A](view3d-check-r13.md#a) |
| `inspect.interference` | — | [R31 · A](view3d-check-r31.md#a) | — |
| `inspect.clearance` | — | — | — |
| `inspect.free_occurrences` | [R18 · C](view3d-check-r18.md#c) | [R18 · C](view3d-check-r18.md#c) | [R18 · C](view3d-check-r18.md#c) |
| `inspect.hole_stacks` | — | — | — |
| `inspect.holes` | — | — | — |
| `inspect.machinability` | — | — | — |
| `inspect.fastener_rationalize` | — | [R20 · B](view3d-check-r20.md#b) | — |
| `inspect.socket_reach` | — | — | — |
| `inspect.sweep_clearance` | [R17 · C](view3d-check-r17.md#c) | [R17 · C](view3d-check-r17.md#c) | [R17 · C](view3d-check-r17.md#c) |
| `inspect.tolerance_stack` | — | — | — |
| `inspect.parameter_sweep` | — | — | — |
| `inspect.parameter_variants` | — | — | — |
| `inspect.classify_points` | — | — | — |
| `inspect.face_kernel_info` | — | — | — |
| `inspect.colored_components` | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) |
| `inspect.surface_types` | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) |
| `inspect.measure` | [R49 · A](view3d-check-r49.md#a) | [R6 · A](view3d-check-r6.md#a) | [R6 · A](view3d-check-r6.md#a) |
| `inspect.compare` | — | — | — |
| `inspect.compare_picture` | — | [R19 · E](view3d-check-r19.md#e) | — |
| `inspect.silhouette` | — | — | — |
| `inspect.section.save` | — | [R28 · C](view3d-check-r28.md#c) | — |
| `inspect.section.show` | [R28 · C](view3d-check-r28.md#c) | — | — |
| `inspect.section.rename` | — | — | [R28 · C](view3d-check-r28.md#c) |
| `inspect.section.delete` | — | — | — |
| `inspect.section.list` | [R28 · C](view3d-check-r28.md#c) | [R28 · C](view3d-check-r28.md#c) | [R28 · C](view3d-check-r28.md#c) |
| `inspect.section` | [R28 · C](view3d-check-r28.md#c) | [R29 · C](view3d-check-r29.md#c) | [R27 · B](view3d-check-r27.md#b) |
| `construct.plane.offset` | [R13 · D](view3d-check-r13.md#d) | [R13 · D](view3d-check-r13.md#d) | [R13 · D](view3d-check-r13.md#d) |
| `construct.plane.at_angle` | — | — | — |
| `construct.plane` | — | — | — |
| `construct.axis` | — | — | — |
| `construct.point` | — | — | — |
| `construct.axis.through_cylinder` | — | — | — |
| `construct.axis.normal_to_face` | — | — | — |
| `construct.axis.two_planes` | — | — | — |
| `construct.axis.two_points` | — | — | — |
| `construct.axis.edge` | — | — | — |
| `construct.point.vertex` | — | — | — |
| `construct.point.two_edges` | — | — | — |
| `construct.point.three_planes` | — | — | — |
| `construct.point.center` | — | — | — |
| `construct.point.edge_plane` | — | — | — |
| `construct.point.along_path` | — | — | — |
| `construct.point.average` | — | — | — |
| `construct.plane.midplane` | — | — | — |
| `construct.plane.two_edges` | — | — | — |
| `construct.plane.axis_point` | — | — | — |
| `construct.plane.three_points` | — | — | — |
| `construct.plane.tangent` | — | — | — |
| `construct.plane.along_path` | — | — | — |
| `construct.plane.perpendicular` | — | — | — |
| `construct.plane.square_to_line` | — | — | — |
| `timeline.compute_all` | [R31 · A](view3d-check-r31.md#a) | [R31 · A](view3d-check-r31.md#a) | [R31 · A](view3d-check-r31.md#a) |
| `timeline.play` | [R24 · A](view3d-check-r24.md#a) | [R33 · C](view3d-check-r33.md#c) | [R33 · C](view3d-check-r33.md#c) |
| `timeline.delete` | [R50 · A](view3d-check-r50.md#a) | [R50 · A](view3d-check-r50.md#a) | [R50 · A](view3d-check-r50.md#a) |
| `timeline.rename` | — | — | — |
| `timeline.group` | [R42 · B](view3d-check-r42.md#b) | [R42 · A](view3d-check-r42.md#a) | [R42 · C](view3d-check-r42.md#c) |
| `timeline.ungroup` | [R41 · B](view3d-check-r41.md#b) | [R41 · A](view3d-check-r41.md#a) | [R41 · C](view3d-check-r41.md#c) |
| `timeline.rename_group` | [R41 · B](view3d-check-r41.md#b) | [R41 · A](view3d-check-r41.md#a) | [R41 · C](view3d-check-r41.md#c) |
| `timeline.move_to_group` | [R41 · B](view3d-check-r41.md#b) | [R41 · A](view3d-check-r41.md#a) | [R41 · C](view3d-check-r41.md#c) |
| `timeline.move_many` | [R43 · B](view3d-check-r43.md#b) | [R43 · A](view3d-check-r43.md#a) | [R43 · C](view3d-check-r43.md#c) |
| `timeline.rollback` | — | [R43 · A](view3d-check-r43.md#a) | — |
| `timeline.roll_to` | [R8 · C](view3d-check-r8.md#c) | [R36 · B](view3d-check-r36.md#b) | [R8 · C](view3d-check-r8.md#c) |
| `timeline.step_back` | [R37 · C](view3d-check-r37.md#c) | [R37 · B](view3d-check-r37.md#b) | [R37 · C](view3d-check-r37.md#c) |
| `timeline.step_forward` | [R40 · B](view3d-check-r40.md#b) | [R39 · A](view3d-check-r39.md#a) | [R37 · C](view3d-check-r37.md#c) |
| `timeline.roll_to_start` | [R40 · B](view3d-check-r40.md#b) | [R40 · A](view3d-check-r40.md#a) | [R39 · A](view3d-check-r39.md#a) |
| `timeline.roll_to_end` | [R50 · A](view3d-check-r50.md#a) | [R50 · A](view3d-check-r50.md#a) | [R50 · A](view3d-check-r50.md#a) |
| `timeline.reorder` | [R43 · B](view3d-check-r43.md#b) | [R43 · A](view3d-check-r43.md#a) | [R43 · C](view3d-check-r43.md#c) |
| `timeline.reorder_many` | [R43 · B](view3d-check-r43.md#b) | [R43 · A](view3d-check-r43.md#a) | [R43 · C](view3d-check-r43.md#c) |
| `timeline.redefine` | [R26 · A](view3d-check-r26.md#a) | [R27 · A](view3d-check-r27.md#a) | — |
| `timeline.dependents` | [R40 · B](view3d-check-r40.md#b) | [R39 · A](view3d-check-r39.md#a) | [R39 · A](view3d-check-r39.md#a) |
| `timeline.suppress` | [R50 · A](view3d-check-r50.md#a) | [R50 · A](view3d-check-r50.md#a) | [R50 · A](view3d-check-r50.md#a) |
| `timeline.edit` | [R47 · B](view3d-check-r47.md#b) | [R47 · A](view3d-check-r47.md#a) | [R47 · C](view3d-check-r47.md#c) |
| `timeline.inspect` | [R44 · B](view3d-check-r44.md#b) | [R44 · A](view3d-check-r44.md#a) | [R44 · C](view3d-check-r44.md#c) |
| `timeline.copy` | [R6 · F](view3d-check-r6.md#f) | — | — |
| `timeline.paste` | [R6 · F](view3d-check-r6.md#f) | — | — |
| `timeline.add` | — | — | — |
| `timeline.export_script` | — | — | — |
| `edit.undo` | [R53 · B](view3d-check-r53.md#b) | [R53 · B](view3d-check-r53.md#b) | [R52 · A](view3d-check-r52.md#a) |
| `edit.redo` | [R53 · B](view3d-check-r53.md#b) | [R53 · B](view3d-check-r53.md#b) | [R51 · B](view3d-check-r51.md#b) |
| `edit.repeat` | [R10 · B](view3d-check-r10.md#b) | [R10 · B](view3d-check-r10.md#b) | [R10 · B](view3d-check-r10.md#b) |
| `edit.checkpoint` | [R44 · B](view3d-check-r44.md#b) | [R44 · A](view3d-check-r44.md#a) | [R44 · C](view3d-check-r44.md#c) |
| `edit.restore_checkpoint` | [R44 · B](view3d-check-r44.md#b) | [R44 · A](view3d-check-r44.md#a) | [R44 · C](view3d-check-r44.md#c) |
| `body.collision` | [R18 · A](view3d-check-r18.md#a) | [R18 · A](view3d-check-r18.md#a) | [R18 · A](view3d-check-r18.md#a) |
| `body.edge_lines` | [R13 · B](view3d-check-r13.md#b) | [R14 · A](view3d-check-r14.md#a) | [R13 · B](view3d-check-r13.md#b) |
| `body.triangle_edges` | [R13 · B](view3d-check-r13.md#b) | [R14 · A](view3d-check-r14.md#a) | [R13 · B](view3d-check-r13.md#b) |
| `body.rename` | — | — | — |
| `body.repair` | — | [R19 · D](view3d-check-r19.md#d) | — |
| `body.remove_history` | — | — | — |
| `body.print_face` | [R20 · C](view3d-check-r20.md#c) | [R20 · B](view3d-check-r20.md#b) | [R18 · A](view3d-check-r18.md#a) |
| `body.print_faces` | [R18 · A](view3d-check-r18.md#a) | [R20 · B](view3d-check-r20.md#b) | [R18 · A](view3d-check-r18.md#a) |
| `browser.reparent` | — | [R19 · D](view3d-check-r19.md#d) | — |
| `browser.group` | — | — | — |
| `browser.ungroup` | — | — | — |
| `browser.rename_group` | — | — | — |
| `browser.move` | — | — | — |
| `browser.order` | [R12 · A](view3d-check-r12.md#a) | [R12 · A](view3d-check-r12.md#a) | [R12 · A](view3d-check-r12.md#a) |
| `browser.show_hidden_at` | — | — | — |
| `browser.visibility` | — | — | — |
| `browser.opacity` | [R13 · C](view3d-check-r13.md#c) | [R14 · A](view3d-check-r14.md#a) | [R13 · C](view3d-check-r13.md#c) |
| `browser.isolate` | [R27 · B](view3d-check-r27.md#b) | — | [R5 · F](view3d-check-r5.md#f) |
| `browser.unisolate` | [R27 · B](view3d-check-r27.md#b) | — | — |
| `browser.toggle_planes` | — | — | — |
| `browser.toggle_reference` | — | — | — |
| `browser.expand_all` | [R7 · B](view3d-check-r7.md#b) | [R7 · B](view3d-check-r7.md#b) | [R7 · B](view3d-check-r7.md#b) |
| `browser.collapse_all` | [R7 · B](view3d-check-r7.md#b) | [R7 · B](view3d-check-r7.md#b) | [R7 · B](view3d-check-r7.md#b) |
| `browser.find` | — | — | — |
| `parameters.change` | [R10 · A](view3d-check-r10.md#a) | [R10 · A](view3d-check-r10.md#a) | [R10 · A](view3d-check-r10.md#a) |
| `parameters.list` | [R12 · B](view3d-check-r12.md#b) | [R12 · B](view3d-check-r12.md#b) | [R12 · B](view3d-check-r12.md#b) |
| `parameters.add` | — | — | — |
| `parameters.rename` | — | — | — |
| `parameters.delete` | — | — | — |
| `parameters.favorite` | [R12 · B](view3d-check-r12.md#b) | [R12 · B](view3d-check-r12.md#b) | [R12 · B](view3d-check-r12.md#b) |
| `parameters.move` | [R12 · B](view3d-check-r12.md#b) | [R12 · B](view3d-check-r12.md#b) | [R12 · B](view3d-check-r12.md#b) |
| `parameters.comment` | — | — | — |
| `parameters.name_driven` | — | — | — |
| `parameters.users` | — | — | — |
| `parameters.graph` | — | — | — |
| `parameters.export` | [R10 · A](view3d-check-r10.md#a) | [R10 · A](view3d-check-r10.md#a) | [R10 · A](view3d-check-r10.md#a) |
| `parameters.import` | [R10 · A](view3d-check-r10.md#a) | [R10 · A](view3d-check-r10.md#a) | [R10 · A](view3d-check-r10.md#a) |
| `parameters.complete` | — | — | — |
| `model.control_net` | — | — | — |
| `model.mesh` | — | — | — |
| `model.edges` | — | — | — |
| `model.faces` | — | — | — |
| `model.threads` | — | — | — |
| `model.body_features` | — | — | — |
| `config.configure` | — | — | — |
| `config.table` | [R14 · C](view3d-check-r14.md#c) | [R15 · B](view3d-check-r15.md#b) | [R14 · C](view3d-check-r14.md#c) |
| `config.column` | — | [R15 · B](view3d-check-r15.md#b) | — |
| `config.row` | [R14 · C](view3d-check-r14.md#c) | [R15 · B](view3d-check-r15.md#b) | [R14 · C](view3d-check-r14.md#c) |
| `config.activate` | [R14 · C](view3d-check-r14.md#c) | [R14 · C](view3d-check-r14.md#c) | [R14 · C](view3d-check-r14.md#c) |
| `config.update_from_design` | — | [R14 · C](view3d-check-r14.md#c) | — |
| `config.preview` | [R14 · C](view3d-check-r14.md#c) | [R14 · C](view3d-check-r14.md#c) | [R14 · C](view3d-check-r14.md#c) |
| `config.rebuild_all` | [R14 · C](view3d-check-r14.md#c) | [R15 · B](view3d-check-r15.md#b) | [R14 · C](view3d-check-r14.md#c) |
| `config.rule` | — | — | — |
| `config.rules` | — | — | — |
| `appearance.assign` | [R13 · B](view3d-check-r13.md#b) | [R14 · A](view3d-check-r14.md#a) | [R13 · B](view3d-check-r13.md#b) |
| `appearance.copy` | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) |
| `appearance.paste` | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) |
| `appearance.favorite` | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) |
| `appearance.chain` | [R13 · C](view3d-check-r13.md#c) | [R14 · A](view3d-check-r14.md#a) | [R13 · C](view3d-check-r13.md#c) |
| `appearance.replace` | [R13 · C](view3d-check-r13.md#c) | [R13 · C](view3d-check-r13.md#c) | — |
| `appearance.library` | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) | [R13 · B](view3d-check-r13.md#b) |
| `appearance.list` | [R13 · C](view3d-check-r13.md#c) | [R13 · C](view3d-check-r13.md#c) | [R13 · C](view3d-check-r13.md#c) |
| `appearance.paint` | [R13 · C](view3d-check-r13.md#c) | [R13 · C](view3d-check-r13.md#c) | — |
| `appearance.pick_up` | [R13 · C](view3d-check-r13.md#c) | [R13 · C](view3d-check-r13.md#c) | — |
| `assembly.propagate` | [R13 · A](view3d-check-r13.md#a) | [R13 · A](view3d-check-r13.md#a) | [R13 · A](view3d-check-r13.md#a) |
| `assembly.constraint.create` | — | [R33 · A](view3d-check-r33.md#a) | — |
| `assembly.constraint.edit` | [R32 · A](view3d-check-r32.md#a) | [R32 · A](view3d-check-r32.md#a) | [R32 · A](view3d-check-r32.md#a) |
| `assembly.bom` | [R10 · C](view3d-check-r10.md#c) | [R10 · C](view3d-check-r10.md#c) | [R10 · C](view3d-check-r10.md#c) |
| `assembly.bom.renumber` | [R10 · C](view3d-check-r10.md#c) | [R10 · C](view3d-check-r10.md#c) | [R10 · C](view3d-check-r10.md#c) |
| `assembly.bom.item.set` | [R10 · C](view3d-check-r10.md#c) | [R10 · C](view3d-check-r10.md#c) | [R10 · C](view3d-check-r10.md#c) |
| `assembly.stability` | — | — | — |
| `assembly.mass_properties` | — | — | — |
