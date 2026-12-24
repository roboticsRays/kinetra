//! The first level follows the ribbon. Additional variants use the sketcher's
//! command IDs, so entry, solving, history and undo all follow the normal path.
use super::*;

pub(super) type Row = (&'static str, &'static str, &'static str);
pub(super) const DESIGN: Row = ("$model", "Box", "Проектирование");
pub(super) const DRAWING: Row = ("$drawing", "DraftingCompass", "Чертёж");
pub(super) const PROGRAMMING: Row = ("$code", "CodeXml", "Программирование");
pub(super) const SIMULATION: Row = ("$simulate", "Orbit", "Симуляция");
pub(super) const NAMES: [&str; 8] = [
    "СОЗДАНИЕ",
    "ИЗМЕНЕНИЕ",
    "ЗАВИСИМОСТИ",
    "КОНФИГУРАЦИИ",
    "АНАЛИЗ",
    "ВСТАВКА",
    "СБОРКА",
    "ВЫБОР",
];
pub(super) const KEYS: [&str; 8] = [
    "create",
    "modify",
    "constraints",
    "configs",
    "analysis",
    "insert",
    "assembly",
    "selection",
];
// Use stable command IDs, independent of menu separators and submenus.
pub(super) const QUICK: [&[&str]; 8] = [
    &["line", "spline.fit_point", "mirror", "dimension"],
    &["fillet", "trim", "offset"],
    &[
        "auto_constrain",
        "constraint.horizontal_vertical",
        "constraint.coincident",
    ],
    &["$config", "#table", "$params"],
    &["@measure", "@intersect"],
    &["@files", "#image", "#mesh"],
    &["$assembly"],
    &["@select"],
];
pub(super) const WIDTHS: [f32; 8] = [258., 207., 207., 193., 144., 189., 133., 120.];
pub(super) const MODEL_NAMES: [&str; 8] = [
    "СОЗДАНИЕ",
    "ИЗМЕНЕНИЕ",
    "КОНФИГУРАЦИИ",
    "ПОСТРОЕНИЯ",
    "АНАЛИЗ",
    "ВСТАВКА",
    "СБОРКА",
    "ВЫБОР",
];
pub(super) const MODEL_KEYS: [&str; 8] = [
    "solid",
    "solidEdit",
    "configs",
    "construction",
    "analysis",
    "insert",
    "assembly",
    "selection",
];
pub(super) const MODEL_WIDTHS: [f32; 8] = [326., 285., 192., 156., 135., 168., 132., 138.];
pub(super) const MODEL_QUICK: [&[usize]; 8] = [
    &[0, 1, 2, 3, 4],
    &[0, 1, 2, 3, 4],
    &[0, 1, 2],
    &[0],
    &[0, 1],
    &[0, 1, 2],
    &[0],
    &[0],
];
const SEP: Row = ("-", "", "");
pub(super) fn rows(menu: &str) -> &'static [Row] {
    match menu {
        "create" => &[
            ("line", "Seg", "Отрезок"),
            ("line.midpoint", "MidLine", "Отрезок от середины"),
            (">rectangle.", "Rect", "Прямоугольник"),
            (">circle.", "Circ", "Окружность"),
            (">arc.", "Arc", "Дуга"),
            (">polygon.", "Poly", "Многоугольник"),
            ("ellipse", "Ellipse", "Эллипс"),
            (">slot.", "Slot", "Паз"),
            (">spline.", "Spline", "Сплайн"),
            ("conic", "Conic", "Коническая кривая"),
            ("point", "Crosshair", "Точка"),
            ("text", "Type", "Текст"),
            SEP,
            ("mirror", "Mir", "Зеркальное отражение"),
            ("pattern.circular", "Circular", "Круговой массив"),
            ("pattern.rectangular", "Grid2x2", "Прямоугольный массив"),
            SEP,
            (">projection", "Proj", "Проецирование и включение"),
            SEP,
            ("dimension", "Dim", "Размер эскиза"),
        ],
        "modify" => &[
            ("fillet", "Fil", "Скругление"),
            (">chamfer.", "Bev", "Фаска"),
            ("blend_curve", "Blend", "Сопряжение кривых"),
            ("offset", "Offset", "Смещение"),
            SEP,
            ("trim", "Chop", "Обрезать"),
            ("move", "Move", "Переместить / копировать"),
            SEP,
            ("$params", "FunctionSquare", "Изменить параметры"),
        ],
        "constraints" => &[
            ("auto_constrain", "Auto", "Автозависимости"),
            (
                "auto_constrain_from_datum",
                "Axis",
                "Автозависимости от базы",
            ),
            SEP,
            (
                "constraint.horizontal_vertical",
                "Horiz",
                "Горизонтальность / вертикальность",
            ),
            ("constraint.coincident", "Coin", "Совпадение"),
            ("constraint.tangent", "Tang", "Касание"),
            ("constraint.equal", "Equal", "Равенство"),
            ("constraint.parallel", "Para", "Параллельность"),
            (
                "constraint.perpendicular",
                "RightAngle",
                "Перпендикулярность",
            ),
            ("constraint.fix", "Lock", "Зафиксировать / освободить"),
            ("constraint.midpoint", "Mid", "Середина"),
            ("constraint.concentric", "Concentric", "Концентричность"),
            ("constraint.collinear", "Collinear", "Коллинеарность"),
            ("constraint.symmetry", "Symmetry", "Симметрия"),
            ("constraint.curvature", "Blend", "Непрерывность кривизны"),
            ("constraint.polygon", "Poly", "Правильный многоугольник"),
        ],
        "analysis" => &[
            ("@measure", "Rule", "Измерить"),
            ("@intersect", "Hatch", "Анализ сечения"),
            ("", "#interference", "Проверка пересечений"),
            ("", "#mass", "Центр масс"),
            SEP,
            ("", "#comb", "Гребёнка кривизны"),
            ("", "#map", "Карта кривизны"),
            ("", "#draft", "Анализ уклонов"),
            ("", "#env", "Анализ по карте окружения"),
            ("", "#iso", "Анализ изопараметрических кривых"),
            ("", "#zebra", "Анализ «Зебра»"),
            SEP,
            ("", "#access", "Анализ доступности"),
            ("", "#radius", "Анализ минимального радиуса"),
            SEP,
            ("$navigator", "List", "Навигатор"),
            SEP,
            ("", "#colors", "Показать цвета компонентов"),
            ("", "#groups", "Показать группы граней сетки"),
            SEP,
            ("$history", "History", "История"),
            ("", "#eco", "Оценка экологичности"),
        ],
        "configs" => &[
            ("$config", "Box", "Конфигурации модели"),
            ("$config", "#table", "Таблица конфигураций"),
            ("$params", "FunctionSquare", "Параметры"),
        ],
        "insert" => &[
            ("@files", "FileOutput", "Вставить SVG / DXF"),
            ("", "#image", "Изображение"),
            ("", "#mesh", "Сетка"),
            ("@project", "Proj", "Проекция"),
        ],
        "assembly" => &[
            ("$assembly", "Boxes", "Сопряжения"),
            ("$components", "Layers", "Компоненты"),
        ],
        "selection" => &[
            ("@select", "MousePointer2", "Выбор"),
            ("@region", "Layers", "Область"),
            ("$filters", "ListFilter", "Фильтры выбора"),
            ("$clear", "X", "Снять выделение"),
        ],
        "projection" => &[
            ("@project", "Proj", "Проецировать"),
            ("@intersect", "Slice", "Пересечение"),
            ("spun_profile", "Rotate3d", "Профиль вращения"),
            ("include_3d", "Box", "Включить 3D-геометрию"),
            ("project_to_surface", "Layers", "Проекция на поверхность"),
            ("intersection_curve", "Spline", "Линия пересечения"),
            ("isoparametric_curve", "Spline", "Изопараметрическая кривая"),
        ],
        "finish" => &[
            ("$finish", "Check", "Завершить эскиз"),
            ("$save", "Save", "Сохранить черновик…"),
            ("$discard", "X", "Отменить эскиз"),
        ],
        "solid" => &[
            ("$sketch", "PenTool", "Создать эскиз"),
            ("$extrude", "Ext", "Выдавливание"),
            ("$revolve", "Revol", "Вращение"),
            ("", "Grid2x2", "Массив"),
            ("$loft", "Layers", "По сечениям"),
        ],
        "solidEdit" => &[
            ("$press_pull", "Ext", "Вытянуть или вдавить"),
            ("$round", "Round", "Скругление"),
            ("$bevel", "Bev", "Фаска"),
            ("$move", "Move", "Переместить или копировать"),
            ("$split_body", "Slice", "Разделить тело"),
        ],
        "construction" => &[
            ("", "Plane", "Смещённая плоскость"),
            ("$sketch", "PenTool", "Эскиз на плоскости"),
        ],
        "normal" => &[
            ("$normal", "Plane", "Вид по нормали"),
            ("$orbit", "Orbit", "Обзор 3D"),
            ("$fit", "Scan", "Вписать"),
        ],
        "view" => &[
            ("$fit", "Scan", "Вписать"),
            ("$normal", "Plane", "Вид по нормали"),
            ("$orbit", "Orbit", "Обзор 3D"),
            ("$left", "PanelLeft", "Дерево модели"),
            ("$right", "PanelRight", "Палитра эскиза"),
        ],
        "workspace" => &[DESIGN, DRAWING, PROGRAMMING, SIMULATION],
        "file" => &[
            ("$save", "Save", "Сохранить черновик…    Ctrl+S"),
            ("$new", "FilePlus2", "Создать проект…"),
            ("$open", "FolderOpen", "Открыть…"),
            ("$home", "House", "Главное меню"),
        ],
        "edit" => &[
            ("$undo", "Undo2", "Отменить"),
            ("$redo", "Redo2", "Повторить"),
            ("copy", "Copy", "Копировать"),
            ("cut", "Chop", "Вырезать"),
            ("paste", "Files", "Вставить"),
            ("delete", "Trash2", "Удалить"),
        ],
        "tools" => &[
            ("$search", "Search", "Поиск команд"),
            (">all", "List", "Все команды"),
            ("$toolbar", "Settings", "Настроить панель инструментов…"),
            ("$params", "FunctionSquare", "Параметры"),
            ("$history", "History", "История"),
            ("$filters", "ListFilter", "Фильтры выбора"),
            ("options", "Settings", "Настройки эскиза"),
        ],
        "help" => &[
            ("$parameter_help", "FunctionSquare", "Параметры и формулы"),
            ("$assembly_help", "Boxes", "Сборки и сопряжения"),
            ("$team_help", "FolderOpen", "Командная работа"),
            ("$about", "CircleHelp", "О программе"),
            ("$updates", "ArrowUpDown", "Проверить обновления"),
            ("$search", "Search", "Поиск команд"),
        ],
        "grid" => &[
            ("$grid", "Grid2x2", "Сетка эскиза"),
            ("$step1", "Grid2x2", "1 мм"),
            ("$step5", "Grid2x2", "5 мм"),
            ("$step10", "Grid2x2", "10 мм"),
        ],
        "zoom" => &[
            ("$fit", "Scan", "Вписать"),
            ("$zoom50", "ZoomOut", "50%"),
            ("$zoom100", "Scan", "100%"),
            ("$zoom200", "ZoomIn", "200%"),
        ],
        _ => &[],
    }
}
pub(super) fn shortcut(key: &str) -> &'static str {
    match key {
        "line" => "L",
        "rectangle.two_point" => "R",
        "circle.center" => "C",
        "@project" => "P",
        "fillet" => "F",
        "dimension" => "D",
        "offset" => "O",
        "trim" => "T",
        "move" => "M",
        "@measure" => "I",
        "$search" => "S",
        _ => "",
    }
}
pub(super) fn entries(menu: &str) -> Vec<Row> {
    if menu == "all" {
        return GROUPS
            .iter()
            .map(|(name, _)| (*name, "ChevronRight", *name))
            .collect();
    }
    for (name, items) in GROUPS {
        if *name == menu {
            return items
                .iter()
                .map(|(key, name)| (*key, "PenTool", *name))
                .collect();
        }
    }
    if menu.ends_with('.') && let Some(methods) = sketch_icons::methods(menu) {
        // The palette and saved toolbars use stable asset indices. Only reorder the menu.
        let mut rows: Vec<Row> = methods.iter().map(|m| (m.id, "PenTool", m.label)).collect();
        rows.sort_by_key(|r| match r.0 {
            "rectangle.two_point" | "arc.three_point" | "polygon.circumscribed" => 0,
            "rectangle.three_point" | "arc.center_point" | "polygon.inscribed" => 1,
            "rectangle.center" => 2,
            "slot.arc_center" => 4,
            _ => 3,
        });
        return rows;
    }
    rows(menu).to_vec()
}
