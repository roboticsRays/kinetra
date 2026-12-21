# Сверка скетчера с SolidCraft · Preview 5

Проверены 169 команд `sketch.*`, 39 видов зависимостей плоского эскиза и 21 вид пространственных зависимостей. Для 21 команды отдельно проверен режим `draw.dimensioned`. Идентификаторы и названия сверены с ответами `find_commands` установленного SolidCraft от 18 декабря 2026 года. Снимок хранится в `tests/solidcraft-sketch-commands.json`. Типы зависимостей взяты из исходного кода движка сборки.

Для обновления отчёта запустите `./tools/audit-sketcher.ps1` из PowerShell 7. Скрипт выполняет релизные тесты, сверяет регистрации команд и перечисления типов в исходном коде с данными нового прогона и останавливается при пропуске. Данные остаются в `tmp/sketch-audit-*`. Запись отчёта происходит только после успешной сверки.

## Как читать результаты

- **Журнал** означает успешный вызов в редакторе с принятым решателем результатом. В дополнительных сценариях проверены сохранение и повторное построение.
- **Вызов** означает успешное выполнение запроса, копирования или экспорта. Эти действия не меняют геометрию в журнале.
- **Сеанс** означает проверку команды на изолированном сеансе движка. В приложении управление документом, переход в 3D и автопроекция реализованы собственными действиями. Отдельной кнопки для каждого такого вызова может не быть.
- **+ размеры** означает, что прошёл и вариант с заданием размеров при построении. Строки зависимостей подтверждают наличие соответствующего типа в решённой модели.
- Проверки полей при 100, 150 и 200% подают события в интерфейс egui. Они охватывают ввод с клавиатуры, смену активного поля, исправление ошибки, отмену, повтор и проверку объёма. Проверки проекций используют тестовые STEP и опорный эскиз. Моделирование на XY, XZ и YZ, выбор областей и операции с телами проверяются отдельными тестами.

Таблица отражает успешно выполненные сценарии. Из неё нельзя заключить, что вручную проверено каждое сочетание параметров, моделей и масштабов интерфейса. Расширенные аргументы доступны через панель команд. Ограничения на доступ к файлам в журнале сохраняются.

## Команды

| Команда | Где искать | Проверено |
|---|---|---|
| `sketch.constraint.along_axis` | 3D / Вдоль оси | Журнал |
| `sketch.arc3d` | 3D / Дуга XYZ | Журнал |
| `sketch.brush_3d` | 3D / Кисть | Журнал |
| `sketch.paste_ink` | 3D / Копия штриха | Журнал |
| `sketch.scale_ink` | 3D / Масштаб штриха | Журнал |
| `sketch.constraint.on_plane` | 3D / На плоскости | Журнал |
| `sketch.line3d` | 3D / Отрезок XYZ | Журнал |
| `sketch.move_ink` | 3D / Перенос штриха | Журнал |
| `sketch.spline3d.control_point` | 3D / По полюсам XYZ | Журнал |
| `sketch.move3d` | 3D / Сместить точку | Журнал |
| `sketch.blend_curve3d` | 3D / Сопряжение XYZ | Журнал |
| `sketch.spline3d` | 3D / Сплайн XYZ | Журнал |
| `sketch.erase_ink` | 3D / Стереть штрих | Журнал |
| `sketch.edit_ink` | 3D / Стиль штриха | Журнал |
| `sketch.point3d` | 3D / Точка XYZ | Журнал |
| `sketch.draw.dimensioned` | Ввод при построении | Журнал |
| `sketch.include_3d` | Внешняя геометрия / Включить 3D | Журнал |
| `sketch.replace` | Внешняя геометрия / Заменить эскиз | Журнал |
| `sketch.isoparametric_curve` | Внешняя геометрия / Изолиния | Журнал |
| `sketch.fit_curves_to_section` | Внешняя геометрия / Контур сечения | Журнал |
| `sketch.intersection_curve` | Внешняя геометрия / Линия пересечения | Журнал |
| `sketch.project_to_surface` | Внешняя геометрия / На поверхность | Журнал |
| `sketch.project` | Внешняя геометрия / Проекция со связью | Журнал |
| `sketch.constraint.pierce` | Внешняя геометрия / Прокол | Журнал |
| `sketch.spun_profile` | Внешняя геометрия / Профиль вращения | Журнал |
| `sketch.intersect` | Внешняя геометрия / Сечение | Журнал |
| `sketch.infinite` | Изменить / Бесконечная | Журнал |
| `sketch.construction` | Изменить / Вспомогательная | Журнал |
| `sketch.paste` | Изменить / Вставить | Журнал |
| `sketch.cut` | Изменить / Вырезать | Журнал |
| `sketch.copy` | Изменить / Копировать | Вызов |
| `sketch.trim` | Изменить / Обрезать | Журнал |
| `sketch.trim.path` | Изменить / Обрезать росчерком | Журнал |
| `sketch.merge_lines` | Изменить / Объединить | Журнал |
| `sketch.centerline` | Изменить / Осевая | Журнал |
| `sketch.offset` | Изменить / Оффсет | Журнал |
| `sketch.extend` | Изменить / Продлить | Журнал |
| `sketch.break` | Изменить / Разбить | Журнал |
| `sketch.point.divide` | Изменить / Разделить | Журнал |
| `sketch.fillet` | Изменить / Скругление | Журнал |
| `sketch.delete` | Изменить / Удалить | Журнал |
| `sketch.chamfer.equal_distance` | Изменить / Фаска | Журнал |
| `sketch.chamfer.two_distance` | Изменить / Фаска 2 длины | Журнал |
| `sketch.chamfer.distance_angle` | Изменить / Фаска по углу | Журнал |
| `sketch.group.make` | Копии и проекции / Группа | Журнал |
| `sketch.inspect` | Копии и проекции / Диагностика | Вызов |
| `sketch.mirror` | Копии и проекции / Зеркало | Журнал |
| `sketch.scale` | Копии и проекции / Масштаб | Журнал |
| `sketch.move` | Копии и проекции / Перенос / поворот | Журнал |
| `sketch.pattern.circular` | Копии и проекции / По кругу | Журнал |
| `sketch.pattern.rectangular` | Копии и проекции / По сетке | Журнал |
| `sketch.loose_ends` | Копии и проекции / Разрывы | Вызов |
| `sketch.loose_ends.tie` | Копии и проекции / Связать концы | Журнал |
| `sketch.spline.fit_tolerance` | Кривые и правка / Аппроксимация | Журнал |
| `sketch.constrainer` | Кривые и правка / Близкое ограничение | Журнал |
| `sketch.unlink_curve_group` | Кривые и правка / Исключить из связи | Журнал |
| `sketch.detach_point` | Кривые и правка / Отделить точку | Журнал |
| `sketch.edit_text` | Кривые и правка / Править текст | Журнал |
| `sketch.equation_curve.edit` | Кривые и правка / Править формулу | Журнал |
| `sketch.transform` | Кривые и правка / Преобразование | Журнал |
| `sketch.dimension_text` | Кривые и правка / Сброс подписи | Журнал |
| `sketch.group.properties` | Кривые и правка / Свойства группы | Журнал |
| `sketch.move_points` | Кривые и правка / Сдвиг точек | Журнал |
| `sketch.move_point` | Кривые и правка / Точка в U,V | Журнал |
| `sketch.spline.control_knots` | Кривые и правка / Узловой сплайн | Журнал |
| `sketch.chain` | Кривые и правка / Цепочка | Вызов |
| `sketch.auto_project` | Настройка и анализ / Автопроекция | Сеанс |
| `sketch.drawing_bounds` | Настройка и анализ / Габариты SVG / DXF | Вызов |
| `sketch.glyphs` | Настройка и анализ / Значки связей | Вызов |
| `sketch.options` | Настройка и анализ / Отображение | Журнал |
| `sketch.snap` | Настройка и анализ / Проверка привязки | Вызов |
| `sketch.solve` | Настройка и анализ / Решение | Вызов |
| `sketch.set_color` | Настройка и анализ / Цвет | Журнал |
| `sketch.export_dxf` | Обмен | Вызов |
| `sketch.export_svg` | Обмен | Вызов |
| `sketch.insert_airfoil` | Обмен | Журнал |
| `sketch.insert_dxf` | Обмен | Журнал |
| `sketch.insert_svg` | Обмен | Журнал |
| `sketch.drag` | Перетаскивание | Журнал |
| `sketch.drag_end` | Перетаскивание | Журнал |
| `sketch.construction_line.bisector` | Построения / Биссектриса | Журнал |
| `sketch.construction_line.vertical` | Построения / Вертикальная | Журнал |
| `sketch.construction_line.horizontal` | Построения / Горизонтальная | Журнал |
| `sketch.construction_line.tangent_external` | Построения / Из внешней точки | Журнал |
| `sketch.construction_line.tangent_at` | Построения / Касательная в точке | Журнал |
| `sketch.construction_line.tangent_two` | Построения / Общая касательная | Журнал |
| `sketch.crosshairs` | Построения / Оси начала | Журнал |
| `sketch.construction_line.parallel` | Построения / Параллельная | Журнал |
| `sketch.construction_line.perpendicular` | Построения / Перпендикулярная | Журнал |
| `sketch.construction_line` | Построения / По точкам | Журнал |
| `sketch.construction_line.angle` | Построения / По углу | Журнал |
| `sketch.auto_constrain` | Размеры и связи / Автосвязи | Журнал |
| `sketch.constraint.vertical` | Размеры и связи / Вертикаль | Журнал |
| `sketch.constraint.horizontal` | Размеры и связи / Горизонталь | Журнал |
| `sketch.constraint.tangent` | Размеры и связи / Касание | Журнал |
| `sketch.constraint.collinear` | Размеры и связи / Коллинеарность | Журнал |
| `sketch.constraint.concentric` | Размеры и связи / Концентричность | Журнал |
| `sketch.constraint.curvature` | Размеры и связи / Кривизна G2 | Журнал |
| `sketch.constraint.parallel` | Размеры и связи / Параллельность | Журнал |
| `sketch.constraint.perpendicular` | Размеры и связи / Перпендикулярность | Журнал |
| `sketch.constraint.polygon` | Размеры и связи / Правильный многоугольник | Журнал |
| `sketch.constraint.equal` | Размеры и связи / Равенство | Журнал |
| `sketch.dimension` | Размеры и связи / Размер | Журнал |
| `sketch.constraint.midpoint` | Размеры и связи / Середина | Журнал |
| `sketch.constraint.symmetry` | Размеры и связи / Симметрия | Журнал |
| `sketch.constraint.coincident` | Размеры и связи / Совпадение | Журнал |
| `sketch.constraint.fix` | Размеры и связи / Фиксация | Журнал |
| `sketch.auto_constrain_from_datum` | Связи и правка / Авто от базы | Журнал |
| `sketch.constraint.horizontal_vertical` | Связи и правка / Авто H/V | Журнал |
| `sketch.spline.insert_point` | Связи и правка / Вставить узел | Журнал |
| `sketch.dimension_tolerance` | Связи и правка / Допуск размера | Журнал |
| `sketch.group.close` | Связи и правка / Закрыть группу | Журнал |
| `sketch.spline.control_polygon` | Связи и правка / Каркас сплайна | Журнал |
| `sketch.spline.reverse` | Связи и правка / Обратить | Журнал |
| `sketch.group.open` | Связи и правка / Открыть группу | Журнал |
| `sketch.blend_curve` | Связи и правка / Переход | Журнал |
| `sketch.spline.handles` | Связи и правка / Показать ручки | Журнал |
| `sketch.group.ungroup` | Связи и правка / Разгруппировать | Журнал |
| `sketch.offset.break` | Связи и правка / Разорвать оффсет | Журнал |
| `sketch.spline.reset_handles` | Связи и правка / Сброс ручек | Журнал |
| `sketch.toggle_driven` | Связи и правка / Справочный | Журнал |
| `sketch.spline.remove_point` | Связи и правка / Удалить узел | Журнал |
| `sketch.toggle_diameter` | Связи и правка / Ø / R | Журнал |
| `sketch.arc.three_point` | Создание / Дуга 3 точки | Журнал + размеры |
| `sketch.arc.center_point` | Создание / Дуга из центра | Журнал + размеры |
| `sketch.rectangle.center` | Создание / Из центра | Журнал + размеры |
| `sketch.arc.tangent` | Создание / Касательная дуга | Журнал |
| `sketch.conic` | Создание / Коника | Журнал |
| `sketch.circle.center` | Создание / Окружность | Журнал + размеры |
| `sketch.line.midpoint` | Создание / От середины | Журнал + размеры |
| `sketch.rectangle.edge_center` | Создание / От середины ребра | Журнал + размеры |
| `sketch.line` | Создание / Отрезок | Журнал + размеры |
| `sketch.rectangle.three_point` | Создание / По 3 точкам | Журнал + размеры |
| `sketch.circle.three_point` | Создание / По 3 точкам ○ | Журнал + размеры |
| `sketch.circle.two_point` | Создание / По диаметру | Журнал + размеры |
| `sketch.rectangle.two_point` | Создание / Прямоугольник | Журнал + размеры |
| `sketch.rectangle.rounded` | Создание / С радиусом | Журнал + размеры |
| `sketch.point` | Создание / Точка | Журнал |
| `sketch.ellipse` | Создание / Эллипс | Журнал + размеры |
| `sketch.link_visibility` | Ссылки / Видимость | Журнал |
| `sketch.resume_link` | Ссылки / Возобновить | Журнал |
| `sketch.freeze_link` | Ссылки / Заморозить | Журнал |
| `sketch.update_references` | Ссылки / Обновить | Журнал |
| `sketch.repair_link` | Ссылки / Переназначить | Журнал |
| `sketch.references` | Ссылки / Показать ссылки | Вызов |
| `sketch.break_link` | Ссылки / Разорвать | Журнал |
| `sketch.remove_link` | Ссылки / Удалить | Журнал |
| `sketch.cancel` | Отмена эскиза | Сеанс |
| `sketch.create` | Создать эскиз → плоскость | Сеанс |
| `sketch.create3d` | Включение XYZ при первой пространственной операции | Сеанс |
| `sketch.edit` | Редактирование сохранённого эскиза | Сеанс |
| `sketch.finish` | Завершить эскиз | Сеанс |
| `sketch.finish_auto_constrain` | Автосвязи → Завершить эскиз | Сеанс |
| `sketch.redefine` | Плоскость профиля в редакторе | Сеанс |
| `sketch.circle.two_tangent` | Фигуры и кривые / 2 касательные | Журнал |
| `sketch.circle.three_tangent` | Фигуры и кривые / 3 касательные | Журнал |
| `sketch.polygon.inscribed` | Фигуры и кривые / Вписанный | Журнал + размеры |
| `sketch.slot.arc_center` | Фигуры и кривые / Дуговой паз | Журнал + размеры |
| `sketch.slot.arc_three_point` | Фигуры и кривые / Дуговой по 3 точкам | Журнал + размеры |
| `sketch.polygon.circumscribed` | Фигуры и кривые / Описанный | Журнал + размеры |
| `sketch.slot.center_point` | Фигуры и кривые / Паз из центра | Журнал + размеры |
| `sketch.slot.center_to_center` | Фигуры и кривые / Паз по центрам | Журнал + размеры |
| `sketch.slot.overall` | Фигуры и кривые / По габариту | Журнал + размеры |
| `sketch.spline.control_point` | Фигуры и кривые / По полюсам | Журнал |
| `sketch.polygon.edge` | Фигуры и кривые / По стороне | Журнал + размеры |
| `sketch.equation_curve` | Фигуры и кривые / По уравнению | Журнал |
| `sketch.spline.fit_point` | Фигуры и кривые / Сплайн | Журнал |
| `sketch.spline.control_point_5` | Фигуры и кривые / Степень 5 | Журнал |
| `sketch.text` | Фигуры и кривые / Текст | Журнал |

## Зависимости 2D

| Тип SolidCraft | После решения |
|---|---|
| `pattern_point` | Создана |
| `pattern_radius` | Создана |
| `coincident` | Создана |
| `point_on_curve` | Создана |
| `point_along` | Создана |
| `horizontal` | Создана |
| `vertical` | Создана |
| `horizontal_points` | Создана |
| `vertical_points` | Создана |
| `parallel` | Создана |
| `perpendicular` | Создана |
| `collinear` | Создана |
| `tangent` | Создана |
| `equal` | Создана |
| `concentric` | Создана |
| `midpoint` | Создана |
| `symmetric` | Создана |
| `symmetric_lines` | Создана |
| `fix` | Создана |
| `pierce` | Создана |
| `distance` | Создана |
| `distance_x` | Создана |
| `distance_y` | Создана |
| `point_line_distance` | Создана |
| `line_circle_distance` | Создана |
| `point_circle_distance` | Создана |
| `circle_circle_distance` | Создана |
| `length` | Создана |
| `line_angle` | Создана |
| `arc_sweep` | Создана |
| `slot_overall_length` | Создана |
| `radius` | Создана |
| `diameter` | Создана |
| `angle` | Создана |
| `smooth` | Создана |
| `arc_length` | Создана |
| `linear_diameter` | Создана |
| `offset_distance` | Создана |
| `pattern_spacing` | Создана |

## Зависимости 3D

| Тип SolidCraft | После решения |
|---|---|
| `coincident` | Создана |
| `point_on_line` | Создана |
| `fix` | Создана |
| `along_axis` | Создана |
| `distance` | Создана |
| `axis_distance` | Создана |
| `angle` | Создана |
| `radius` | Создана |
| `parallel` | Создана |
| `perpendicular` | Создана |
| `collinear` | Создана |
| `equal` | Создана |
| `tangent` | Создана |
| `parallel_to_plane` | Создана |
| `perpendicular_to_plane` | Создана |
| `tangent_curve` | Создана |
| `tangent_to_plane` | Создана |
| `on_plane` | Создана |
| `plane_distance` | Создана |
| `plane_angle` | Создана |
| `point_on_curve` | Создана |
