# Ручная проверка Preview 5 R3–R11

Буква указывает на [описание ручного опыта](sketcher-ui-review.md). Прочерк означает «не проверено», включая недоступные действия. Запуск теста или совпадение имён в реестре не меняет статус. В столбцах указан масштаб Windows.

| Команда или тип | Интерфейс | 100% | 150% | 200% |
|---|---|---|---|---|
| `sketch.constraint.along_axis` | 3D / Вдоль оси | Т | Т | Т |
| `sketch.arc3d` | 3D / Дуга XYZ | Т | Т | Т |
| `sketch.brush_3d` | 3D / Кисть | У | У | У |
| `sketch.paste_ink` | 3D / Копия штриха | У | У | У |
| `sketch.scale_ink` | 3D / Масштаб штриха | У | У | У |
| `sketch.constraint.on_plane` | 3D / На плоскости | Т | Т | Т |
| `sketch.line3d` | 3D / Отрезок XYZ | Т | Т | Т |
| `sketch.move_ink` | 3D / Перенос штриха | У | У | У |
| `sketch.spline3d.control_point` | 3D / По полюсам XYZ | Т | Т | Т |
| `sketch.move3d` | 3D / Сместить точку | Т | Т | Т |
| `sketch.blend_curve3d` | 3D / Сопряжение XYZ | Т | Т | Т |
| `sketch.spline3d` | 3D / Сплайн XYZ | Т | Т | Т |
| `sketch.erase_ink` | 3D / Стереть штрих | У | У | У |
| `sketch.edit_ink` | 3D / Стиль штриха | У | У | У |
| `sketch.point3d` | 3D / Точка XYZ | Т | Т | Т |
| `sketch.draw.dimensioned` | Ввод при построении | П | А | А |
| `sketch.include_3d` | Внешняя геометрия / Включить 3D | Ч | Ч | Ч |
| `sketch.replace` | Внешняя геометрия / Заменить эскиз | Ч | Ч | Ч |
| `sketch.isoparametric_curve` | Внешняя геометрия / Изолиния | Ч | Ч | Ч |
| `sketch.fit_curves_to_section` | Внешняя геометрия / Контур сечения | Ч | Ч | Ч |
| `sketch.intersection_curve` | Внешняя геометрия / Линия пересечения | Щ | Щ | Щ |
| `sketch.project_to_surface` | Внешняя геометрия / На поверхность | Щ | Щ | Щ |
| `sketch.project` | Внешняя геометрия / Проекция со связью | Ч | Ч | Ч |
| `sketch.constraint.pierce` | Внешняя геометрия / Прокол | Ч | Ч | Ч |
| `sketch.spun_profile` | Внешняя геометрия / Профиль вращения | Ч | Ч | Ч |
| `sketch.intersect` | Внешняя геометрия / Сечение | Ч | Ч | Ч |
| `sketch.infinite` | Изменить / Бесконечная | Р | Л | Л |
| `sketch.construction` | Изменить / Вспомогательная | Р | Л | Л |
| `sketch.paste` | Изменить / Вставить | П | Г | Г |
| `sketch.cut` | Изменить / Вырезать | П | Г | Г |
| `sketch.copy` | Изменить / Копировать | П | Г | Г |
| `sketch.trim` | Изменить / Обрезать | Р | Л | Л |
| `sketch.trim.path` | Изменить / Обрезать росчерком | Р | Л | Л |
| `sketch.merge_lines` | Изменить / Объединить | Р | Л | Л |
| `sketch.centerline` | Изменить / Осевая | Р | Л | Л |
| `sketch.offset` | Изменить / Оффсет | Р | Л | Л |
| `sketch.extend` | Изменить / Продлить | Р | Л | Л |
| `sketch.break` | Изменить / Разбить | Р | Л | Л |
| `sketch.point.divide` | Изменить / Разделить | Р | Л | Л |
| `sketch.fillet` | Изменить / Скругление | Р | Л | Л |
| `sketch.delete` | Изменить / Удалить | Х | Х | Х |
| `sketch.chamfer.equal_distance` | Изменить / Фаска | Р | Л | Л |
| `sketch.chamfer.two_distance` | Изменить / Фаска 2 длины | Р | Л | Л |
| `sketch.chamfer.distance_angle` | Изменить / Фаска по углу | Р | Л | Л |
| `sketch.group.make` | Копии и проекции / Группа | О | О | О |
| `sketch.inspect` | Копии и проекции / Диагностика | П | Г | Г |
| `sketch.mirror` | Копии и проекции / Зеркало | Н | Н | Н |
| `sketch.scale` | Копии и проекции / Масштаб | О | О | О |
| `sketch.move` | Копии и проекции / Перенос / поворот | О | О | О |
| `sketch.pattern.circular` | Копии и проекции / По кругу | Н | Н | Н |
| `sketch.pattern.rectangular` | Копии и проекции / По сетке | Н | Н | Н |
| `sketch.loose_ends` | Копии и проекции / Разрывы | П | Г | Г |
| `sketch.loose_ends.tie` | Копии и проекции / Связать концы | Х | Х | Х |
| `sketch.spline.fit_tolerance` | Кривые и правка / Аппроксимация | М | М | М |
| `sketch.constrainer` | Кривые и правка / Близкое ограничение | Х | Х | Х |
| `sketch.unlink_curve_group` | Кривые и правка / Исключить из связи | Х | Х | Х |
| `sketch.detach_point` | Кривые и правка / Отделить точку | Х | Х | Х |
| `sketch.edit_text` | Кривые и правка / Править текст | Н | Н | Н |
| `sketch.equation_curve.edit` | Кривые и правка / Править формулу | М | М | М |
| `sketch.transform` | Кривые и правка / Преобразование | Н | Н | Н |
| `sketch.dimension_text` | Кривые и правка / Сброс подписи | П | В | В |
| `sketch.group.properties` | Кривые и правка / Свойства группы | О | О | О |
| `sketch.move_points` | Кривые и правка / Сдвиг точек | Х | Х | Х |
| `sketch.move_point` | Кривые и правка / Точка в U,V | Х | Х | Х |
| `sketch.spline.control_knots` | Кривые и правка / Узловой сплайн | М | М | М |
| `sketch.chain` | Кривые и правка / Цепочка | П | Г | Г |
| `sketch.auto_project` | Настройка и анализ / Автопроекция | Ц | Ц | Ч |
| `sketch.drawing_bounds` | Настройка и анализ / Габариты SVG / DXF | Ц | Ц | Ц |
| `sketch.glyphs` | Настройка и анализ / Значки связей | С | К | К |
| `sketch.options` | Настройка и анализ / Отображение | И | И | И |
| `sketch.snap` | Настройка и анализ / Проверка привязки | С | К | К |
| `sketch.solve` | Настройка и анализ / Решение | П | В | В |
| `sketch.set_color` | Настройка и анализ / Цвет | Ц | Ц | Ц |
| `sketch.export_dxf` | Обмен | Ш | Ш | Ш |
| `sketch.export_svg` | Обмен | Ш | Ш | Ш |
| `sketch.insert_airfoil` | Обмен | Ц | Ц | Ц |
| `sketch.insert_dxf` | Обмен | Ц | Ц | Ц |
| `sketch.insert_svg` | Обмен | Ц | Ц | Ц |
| `sketch.drag` | Перетаскивание | Х | Х | Х |
| `sketch.drag_end` | Перетаскивание | Х | Х | Х |
| `sketch.construction_line.bisector` | Построения / Биссектриса | З | З | З |
| `sketch.construction_line.vertical` | Построения / Вертикальная | З | З | З |
| `sketch.construction_line.horizontal` | Построения / Горизонтальная | З | З | З |
| `sketch.construction_line.tangent_external` | Построения / Из внешней точки | З | З | З |
| `sketch.construction_line.tangent_at` | Построения / Касательная в точке | З | З | З |
| `sketch.construction_line.tangent_two` | Построения / Общая касательная | З | З | З |
| `sketch.crosshairs` | Построения / Оси начала | З | З | З |
| `sketch.construction_line.parallel` | Построения / Параллельная | З | З | З |
| `sketch.construction_line.perpendicular` | Построения / Перпендикулярная | З | З | З |
| `sketch.construction_line` | Построения / По точкам | З | З | З |
| `sketch.construction_line.angle` | Построения / По углу | З | З | З |
| `sketch.auto_constrain` | Размеры и связи / Автосвязи | Х | Х | Х |
| `sketch.constraint.vertical` | Размеры и связи / Вертикаль | С | Е | Е |
| `sketch.constraint.horizontal` | Размеры и связи / Горизонталь | С | Е | Е |
| `sketch.constraint.tangent` | Размеры и связи / Касание | Т | Т | Т |
| `sketch.constraint.collinear` | Размеры и связи / Коллинеарность | Т | Т | Т |
| `sketch.constraint.concentric` | Размеры и связи / Концентричность | Ф | Ф | Ф |
| `sketch.constraint.curvature` | Размеры и связи / Кривизна G2 | Ф | Ф | Ф |
| `sketch.constraint.parallel` | Размеры и связи / Параллельность | О | О | Т |
| `sketch.constraint.perpendicular` | Размеры и связи / Перпендикулярность | О | О | Т |
| `sketch.constraint.polygon` | Размеры и связи / Правильный многоугольник | Х | Х | Х |
| `sketch.constraint.equal` | Размеры и связи / Равенство | О | О | Т |
| `sketch.dimension` | Размеры и связи / Размер | П | Е | Е |
| `sketch.constraint.midpoint` | Размеры и связи / Середина | Ф | Ф | Ф |
| `sketch.constraint.symmetry` | Размеры и связи / Симметрия | Ф | Ф | Ф |
| `sketch.constraint.coincident` | Размеры и связи / Совпадение | П | Т | Т |
| `sketch.constraint.fix` | Размеры и связи / Фиксация | П | В | В |
| `sketch.auto_constrain_from_datum` | Связи и правка / Авто от базы | Х | Х | Х |
| `sketch.constraint.horizontal_vertical` | Связи и правка / Авто H/V | О | Ж | О |
| `sketch.spline.insert_point` | Связи и правка / Вставить узел | М | М | М |
| `sketch.dimension_tolerance` | Связи и правка / Допуск размера | П | В | В |
| `sketch.group.close` | Связи и правка / Закрыть группу | О | О | О |
| `sketch.spline.control_polygon` | Связи и правка / Каркас сплайна | М | М | М |
| `sketch.spline.reverse` | Связи и правка / Обратить | М | М | М |
| `sketch.group.open` | Связи и правка / Открыть группу | О | О | О |
| `sketch.blend_curve` | Связи и правка / Переход | Х | Х | Х |
| `sketch.spline.handles` | Связи и правка / Показать ручки | М | М | М |
| `sketch.group.ungroup` | Связи и правка / Разгруппировать | О | О | О |
| `sketch.offset.break` | Связи и правка / Разорвать оффсет | Р | Л | Л |
| `sketch.spline.reset_handles` | Связи и правка / Сброс ручек | М | М | М |
| `sketch.toggle_driven` | Связи и правка / Справочный | П | В | В |
| `sketch.spline.remove_point` | Связи и правка / Удалить узел | М | М | М |
| `sketch.toggle_diameter` | Связи и правка / Ø / R | П | В | В |
| `sketch.arc.three_point` | Создание / Дуга 3 точки | И | И | И |
| `sketch.arc.center_point` | Создание / Дуга из центра | И | И | И |
| `sketch.rectangle.center` | Создание / Из центра | И | И | И |
| `sketch.arc.tangent` | Создание / Касательная дуга | Р | Л | Л |
| `sketch.conic` | Создание / Коника | И | И | И |
| `sketch.circle.center` | Создание / Окружность | Н | Б | Б |
| `sketch.line.midpoint` | Создание / От середины | И | И | И |
| `sketch.rectangle.edge_center` | Создание / От середины ребра | И | И | И |
| `sketch.line` | Создание / Отрезок | Н | А | А |
| `sketch.rectangle.three_point` | Создание / По 3 точкам | И | И | И |
| `sketch.circle.three_point` | Создание / По 3 точкам ○ | И | И | И |
| `sketch.circle.two_point` | Создание / По диаметру | И | И | И |
| `sketch.rectangle.two_point` | Создание / Прямоугольник | П | Б | Б |
| `sketch.rectangle.rounded` | Создание / С радиусом | И | И | И |
| `sketch.point` | Создание / Точка | С | Е | Е |
| `sketch.ellipse` | Создание / Эллипс | И | И | И |
| `sketch.link_visibility` | Ссылки / Видимость | Ч | Ч | Ч |
| `sketch.resume_link` | Ссылки / Возобновить | Ч | Ч | Ч |
| `sketch.freeze_link` | Ссылки / Заморозить | Ч | Ч | Ч |
| `sketch.update_references` | Ссылки / Обновить | Ч | Ч | Ч |
| `sketch.repair_link` | Ссылки / Переназначить | Ч | Ч | Ч |
| `sketch.references` | Ссылки / Показать ссылки | Ч | Ч | Ч |
| `sketch.break_link` | Ссылки / Разорвать | Ч | Ч | Ч |
| `sketch.remove_link` | Ссылки / Удалить | Ч | Ч | Ч |
| `sketch.cancel` | Отмена эскиза | Р | Е | Е |
| `sketch.create` | Создать эскиз → плоскость | П | Д | Д |
| `sketch.create3d` | Включение XYZ при первой пространственной операции | — | — | — |
| `sketch.edit` | Редактирование сохранённого эскиза | П | Е | Е |
| `sketch.finish` | Завершить эскиз | П | Д | Д |
| `sketch.finish_auto_constrain` | Автосвязи → Завершить эскиз | — | — | — |
| `sketch.redefine` | Плоскость профиля в редакторе | П | Е | К |
| `sketch.circle.two_tangent` | Фигуры и кривые / 2 касательные | З | З | З |
| `sketch.circle.three_tangent` | Фигуры и кривые / 3 касательные | З | З | З |
| `sketch.polygon.inscribed` | Фигуры и кривые / Вписанный | И | И | И |
| `sketch.slot.arc_center` | Фигуры и кривые / Дуговой паз | И | И | И |
| `sketch.slot.arc_three_point` | Фигуры и кривые / Дуговой по 3 точкам | И | И | И |
| `sketch.polygon.circumscribed` | Фигуры и кривые / Описанный | И | И | И |
| `sketch.slot.center_point` | Фигуры и кривые / Паз из центра | И | И | И |
| `sketch.slot.center_to_center` | Фигуры и кривые / Паз по центрам | И | И | И |
| `sketch.slot.overall` | Фигуры и кривые / По габариту | И | И | И |
| `sketch.spline.control_point` | Фигуры и кривые / По полюсам | М | М | М |
| `sketch.polygon.edge` | Фигуры и кривые / По стороне | И | И | И |
| `sketch.equation_curve` | Фигуры и кривые / По уравнению | М | М | М |
| `sketch.spline.fit_point` | Фигуры и кривые / Сплайн | И | И | И |
| `sketch.spline.control_point_5` | Фигуры и кривые / Степень 5 | М | М | М |
| `sketch.text` | Фигуры и кривые / Текст | Н | Н | Н |
| `pattern_point` | 2D | Н | Н | Н |
| `pattern_radius` | 2D | Н | Н | Н |
| `coincident` | 2D | П | Т | Ы |
| `point_on_curve` | 2D | Ф | Ф | Ф |
| `point_along` | 2D | Р | Л | Л |
| `horizontal` | 2D | П | Б | Б |
| `vertical` | 2D | О | Б | Б |
| `horizontal_points` | 2D | С | Е | Е |
| `vertical_points` | 2D | С | Е | Е |
| `parallel` | 2D | О | О | О |
| `perpendicular` | 2D | О | О | О |
| `collinear` | 2D | Р | Л | Л |
| `tangent` | 2D | Р | З | З |
| `equal` | 2D | И | И | И |
| `concentric` | 2D | Ф | Ф | Ф |
| `midpoint` | 2D | И | И | И |
| `symmetric` | 2D | Ф | Ф | Ф |
| `symmetric_lines` | 2D | Ф | Ф | Ф |
| `fix` | 2D | П | В | В |
| `pierce` | 2D | Ч | Ч | Ч |
| `distance` | 2D | Ф | Ф | Ф |
| `distance_x` | 2D | С | Е | Е |
| `distance_y` | 2D | С | Е | Е |
| `point_line_distance` | 2D | Ф | Ф | Ф |
| `line_circle_distance` | 2D | Ф | Ф | Ф |
| `point_circle_distance` | 2D | Ф | Ф | Ф |
| `circle_circle_distance` | 2D | Ф | Ф | Ф |
| `length` | 2D | П | А | А |
| `line_angle` | 2D | П | А | А |
| `arc_sweep` | 2D | Ф | Ф | Ф |
| `slot_overall_length` | 2D | Ф | Ф | Ф |
| `radius` | 2D | П | В | В |
| `diameter` | 2D | П | Б | Б |
| `angle` | 2D | Р | Л | Л |
| `smooth` | 2D | Ф | Ф | Ф |
| `arc_length` | 2D | Ф | Ф | Ф |
| `linear_diameter` | 2D | Ф | Ф | Ф |
| `offset_distance` | 2D | Р | Л | Л |
| `pattern_spacing` | 2D | Н | Н | Н |
| `coincident` | 3D | Т | Т | Т |
| `point_on_line` | 3D | Т | Т | Т |
| `fix` | 3D | Т | Т | Т |
| `along_axis` | 3D | Т | Т | Т |
| `distance` | 3D | Т | Т | Т |
| `axis_distance` | 3D | Т | Т | Т |
| `angle` | 3D | Т | Т | Т |
| `radius` | 3D | Т | Т | Т |
| `parallel` | 3D | Т | Т | Т |
| `perpendicular` | 3D | Т | Т | Т |
| `collinear` | 3D | Т | Т | Т |
| `equal` | 3D | Т | Т | Т |
| `tangent` | 3D | Т | Т | Т |
| `parallel_to_plane` | 3D | Т | Т | Т |
| `perpendicular_to_plane` | 3D | Т | Т | Т |
| `tangent_curve` | 3D | Т | Т | Т |
| `tangent_to_plane` | 3D | Т | Т | Т |
| `on_plane` | 3D | Т | Т | Т |
| `plane_distance` | 3D | Т | Т | Т |
| `plane_angle` | 3D | Т | Т | Т |
| `point_on_curve` | 3D | Т | Т | Т |
