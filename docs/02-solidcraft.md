# Разбор исходников SolidCraft

## Границы исследования и устройство системы

На 15.12.2026 в реестре установленных приложений Windows обнаружен SolidCraft **0.63.0**. Для сравнения прочитан [манифест тега v0.63.0](https://github.com/tangency-labs/solidcraft/blob/v0.63.0/Cargo.toml) и выборка файлов этого тега. Основной срез — [коммит b6d3fd5969dd](https://github.com/tangency-labs/solidcraft/commit/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9), версия workspace **0.65.0**. Все ссылки ниже закреплены на этом коммите.

Проведён статический разбор. Версия в реестре не доказывает тождество бинарного файла тегу. Сборка, сравнение скорости и проверка установленного приложения в этом исследовании не проводились.

| Узел исходников | Что обнаружено | Вывод для Кинетра |
| --- | --- | --- |
| [Cargo.toml](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/Cargo.toml) и [слои](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/docs/architecture.md) | Rust 2024, минимальная версия 1.95 в корневом манифесте, вложенные рабочие области и локальные патчи | Сохранять воспроизводимый снимок с зависимостями и проверять разрешённый граф сборки |
| [Интерфейс ядра](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/kernel-api/src/lib.rs#L445) и [маршрутизатор](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/kernel/src/lib.rs) | Контракт Backend, выбор операций, [адаптер SolidCore](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/kernel-solidcore/Cargo.toml) | Скрывать типы поставщика за своим адаптером. Не переписывать математику до проверки |
| [Эскиз](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/sketch/src/lib.rs) | Численное решение ограничений, оценка степеней свободы и поиск замкнутых областей | Проверить вырожденные и конфликтующие контуры на общем наборе |
| [Документ](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/doc/src/lib.rs) и [структура](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/doc/src/document.rs#L6990) | Параметры, история операций, частичный пересчёт, предупреждения чтения и версия | Одна авторитетная модель, проверка частичного пересчёта полным |
| [Файлы](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/io/src/lib.rs) и [восстановление](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/recovery.rs) | Контейнер .sc, старое расширение .solidcraft, кэши отображения и отдельные аварийные копии | Сохранять ревизию и полезные данные отдельно от производных изображений |
| [Окно](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/ui-egui/src/lib.rs) и [видовая область](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/viewport/src/lib.rs) | Панели передают команды сессии, камера и процессорная растеризация выделены в отдельный модуль | Сделать собственную оболочку. Возможность вывести всё окно на слабом GPU проверить отдельно |

### Контрольная сборка для P0.01

Проверять исходное дерево в отдельном каталоге на закреплённом коммите. По [инструкции сборки](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/docs/building.md) и [примеру кронштейна](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/examples/bracket.json) можно сначала получить результат штатной консольной утилиты. Ниже приведён план проверки в корне отдельной копии SolidCraft.

```sh
cargo build --locked --release -p solidcraft-cli
cargo run --locked --release -p solidcraft-cli -- commands
cargo run --locked --release -p solidcraft-cli -- run examples/bracket.json --out ref.step
```

Сохранить версии компилятора, признаки сборки, реестр команд, выходной STEP и код завершения. Затем сравнить тот же пример через внешний адаптер. Собственную контрольную пластину проверять отдельным тестом.

---

## Путь команды и путь чертежа

**Изменение модели.** В [Session::execute](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/lib.rs#L5559) проверяется возможность вызова плагина, ищется команда, затем движок проверяет параметры и состояние редактирования. В [модуле схем](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/schema/mod.rs) предусмотрены уровни Off, Warn и Strict. Охват типизированными контрактами зависит от конкретной команды. В [проверке пакетов](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/batch_preflight.rs) ошибки имени или схемы можно обнаружить до исполнения. Существование будущей грани проверяется только на соответствующем шаге.

**Следствие.** В Кинетра нужен собственный короткий список версионированных действий с полной проверкой. Неизвестный ввод отклоняется до передачи в движок. Предварительный разбор пакета дополняется пробным исполнением на изолированной копии.

**Чертёж.** [Drawing](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/doc/src/drawing.rs#L165) содержит источники и листы. [Sheet](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/doc/src/drawing.rs#L367) хранит оформление. [DraftingProfile](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/doc/src/drafting_profile.rs#L103) задаёт правила записи чисел, среди встроенных вариантов найдены ISO и ASME. Сохранённая копия профиля защищает от скрытой смены формата. В этом списке профиля ЕСКД нет.

[Геометрические функции](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/feature-drawing/src/lib.rs) отделены от [раскладки размеров](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/drawing_dimension_paper.rs) в миллиметрах бумаги. [Построитель SheetScene](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/drawing_scene.rs#L842) собирает элементы для страницы и экспорта. Это хорошая точка сравнения со своей сценой. До выбора адаптера надо проверить доступность кривых, типов линий и устойчивых ссылок без UI.

| Сравнение с тегом 0.63.0 | Решение |
| --- | --- |
| В обоих срезах есть единая точка Session::execute. Исходники engine, kernel-api, io и drawing изменились | Для проверки обновлений воспроизводить одну последовательность команд с двумя зафиксированными сборками |
| В [старом профиле](https://github.com/tangency-labs/solidcraft/blob/v0.63.0/crates/doc/src/drafting_profile.rs) отсутствует добавленный в новом срезе метод from_record с проверкой объектной формы вложенных записей | Добавить повреждённые записи, будущую версию и старые листы в тесты чтения |
| Содержимое LICENSE-BRAND и crates/mcp/src/lib.rs совпало в выборке | Не распространять вывод на другие файлы или на поведение всего сервера |

### Как адаптировать изменение ширины

В [реестре параметров](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/cmd/parameters.rs#L42) команда `parameters.change` связана с [обработчиком change_param](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/cmd/parameters.rs#L301). Он допускает переименование и удаление. Для действия Кинетра `parameter.set` разрешаем только установку значения уже существующего редактируемого параметра. Число и единицы преобразуются в выражение самим адаптером.

```json
{"command":"parameters.change","params":{"name":"width","expression":"100 mm"}}
```

Для одновременной правки нескольких существующих параметров есть [ветка change_many](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/src/cmd/parameters.rs#L611). Проверить один пересчёт группы и отсутствие частичного изменения при отказе. Это отдельный тест от проверки транзакции всего проекта, которая включает и чертежи.

---

## Способ заимствования и лицензии

| Вариант | Выгода | Риск и условие выбора |
| --- | --- | --- |
| A. Свой клиент поверх проверенной части engine, doc и io | Сразу доступны сессия, эскизы, операции и обмен | Приоритет P0. Взять, если работает независимая сборка, можно ограничить действия и получить топологию без связи с UI |
| B. Полный форк с новой оболочкой | Больше готовых команд и панелей | Высокая стоимость замены графики, обновлений и проверки лишних подсистем. Рассмотреть при доказанном выигрыше на прототипе |
| C. Собственное дерево операций поверх более узкого адаптера SolidCore | Меньше связей с приложением, свобода формата | Запасной путь при неприемлемой связности A. Потребуются свой пересчёт и интеграция решателя. Переоценить P2–P5 |

[Сервер MCP](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/mcp/src/lib.rs) связывает агентов с локальной или открытой сессией. Такой канал удобен для сравнения результатов в лаборатории. В выпуске Кинетра не требуется запущенный SolidCraft. [Приложение](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/apps/solidcraft/Cargo.toml) включает статистику в исходный набор возможностей, а [движок](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/crates/engine/Cargo.toml) содержит зависимости от скриптов и сетевых библиотек. Отключение одной опции недостаточно для доказательства автономности.

### До переноса любого кода

1. Зафиксировать SHA, дерево зависимостей, применённые патчи, файлы и правообладателей. Для кода с двойной лицензией [MIT](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/LICENSE-MIT) или [Apache-2.0](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/LICENSE-APACHE) зафиксировать выбранный вариант и требуемые уведомления. Отдельно учесть [SolidCore](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/solidcore/LICENSE), [vendor](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/vendor/README.md) и [атрибуцию ресурсов](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/ATTRIBUTION.md).
2. По [LICENSE-BRAND](https://github.com/tangency-labs/solidcraft/blob/b6d3fd5969dd84718e6aa4865e7967319d6fd7c9/LICENSE-BRAND) имя, логотип, значок приложения и часть интерфейсных SVG регулируются отдельно. Проектировать оригинальные значки, оформление и установщик. Проверить доступность названия Кинетра на целевых рынках до публикации.
3. Перед поставкой сверить перечень компонентов и лицензий, изменения, NOTICE и права на шрифты. Собственную лицензию продукта оставить открытым решением владельца. Эта записка не заменяет юридической проверки.

В текущую папку не внесены исходный код, графика или бинарные файлы SolidCraft.
