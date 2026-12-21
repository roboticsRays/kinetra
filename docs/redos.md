# Кинетра для РЕД ОС 7.3 «Муром» x86-64

## Установка и запуск

Сохраните [RPM](https://github.com/roboticsRays/kinetra/releases/download/v0.8.0-preview.9/kinetra-0.8.0-0.preview.9.1.redos7_3.x86_64.rpm) и [файл контрольной суммы](https://github.com/roboticsRays/kinetra/releases/download/v0.8.0-preview.9/kinetra-0.8.0-0.preview.9.1.redos7_3.x86_64.rpm.sha256) в отдельную пустую папку. Откройте в ней терминал и проверьте файл.

```bash
sha256sum -c kinetra-*.rpm.sha256
```

При успешной проверке установите пакет и запустите программу.

```bash
sudo dnf install ./kinetra-*.rpm
kinetra --version
kinetra
```

Для установки используется [DNF РЕД ОС](https://redos.red-soft.ru/base/faq/faq-rpm-dnf/).
Контрольная сумма позволяет проверить целостность файла. Тестовая сборка не подписана.
На машине без сети заранее подготовьте зависимости из репозитория РЕД ОС 7.3.
Если они уже установлены, используйте `sudo dnf --disablerepo='*' install ./kinetra-*.rpm`.

Запускайте **Кинетру** из меню приложений или командой `kinetra` от обычного пользователя.
Нужен графический сеанс X11 или Wayland. При проблемах с драйвером попробуйте
`WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1 kinetra` в сеансе X11 с Mesa.

## Пример проекта

Примеры в `/usr/share/kinetra/examples` доступны для чтения. Для правки скопируйте
папку проекта целиком. Следующие команды создадут отдельный рабочий каталог и
построят PDF без запуска графического интерфейса.

```bash
work=$(mktemp -d "$HOME/Кинетра.XXXXXX")
cp -R /usr/share/kinetra/examples/Робот "$work/"
kinetra --drawing "$work/Робот/Сборка.sldrcad" "$work/Сборка.pdf"
kinetra "$work/Робот/project.sldrproj"
```

Справка находится в `/usr/share/doc/kinetra`, лицензии компонентов и перечень
зависимостей — в `/usr/share/licenses/kinetra`. Для черновиков используется
`${XDG_STATE_HOME:-$HOME/.local/state}/Kinetra/Drafts`.

## Обновление и удаление

Для перехода на более новый RPM установите его через DNF. Удаление выполняется
командой `sudo dnf remove kinetra`. Проекты и черновики в домашней папке
не входят в пакет.
