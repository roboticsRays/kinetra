use super::*;

impl Editor {
    pub(in crate::editor::folder) fn team_button(&mut self, ui: &mut Ui) {
        let Some(p) = &mut self.folder else { return };
        let team = &mut p.team;
        let problem = !team.problem.is_empty() || !team.conflicts.is_empty();
        let label = if problem {
            "Команда · !".into()
        } else if !team.peers.is_empty() || team.presence.is_some() {
            format!(
                "Команда · {}",
                team.peers.len() + usize::from(team.presence.is_some())
            )
        } else {
            "Команда".to_string()
        };
        let mut caption = RichText::new(label).strong();
        if problem {
            caption = caption.color(ui.visuals().error_fg_color);
        }
        let response = ui.button(caption);
        if response.clicked() {
            team.open = !team.open;
        }
        response.on_hover_ui(|ui| {
            ui.label("Командная работа в общей папке");
            if !team.problem.is_empty() {
                ui.label(&team.problem);
            }
            for name in &team.conflicts {
                ui.label(format!("Конфликт · {name}"));
            }
            for peer in &team.peers {
                ui.label(format!("{} · {}", peer.name, peer.part));
            }
            if !team.status.is_empty() {
                ui.label(&team.status);
            }
        });
        if let Some(owner) = team.external(filename(&self.path)) {
            ui.label(
                RichText::new(format!("Только просмотр · редактирует {owner}"))
                    .strong()
                    .color(ui.colors().accent),
            )
            .on_hover_text("Деталь станет доступна после завершения редактирования");
        }
    }

    pub(in crate::editor) fn team_window(&mut self, ctx: &Context) {
        let busy = self.team_busy() || self.code.dirty();
        let Some(p) = &mut self.folder else { return };
        let team = &mut p.team;
        if !team.open {
            return;
        }
        let mut open = true;
        let mut copy = false;
        let part = filename(&self.path).to_owned();
        let mut pin = false;
        let mut finish = false;
        Window::new("Командная работа").default_width(460.).default_height(590.).resizable(true).vscroll(true).open(&mut open).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.strong("Общая папка проекта");
                if ui.link("Инструкция со скриншотами").clicked(){self.shell.guide.team();}
            });
            ui.label(p.root.to_string_lossy().as_ref());
            ui.small("Откройте эту же папку на каждом компьютере. Сохранённые модели и общая книга обновляются автоматически.");
            ui.horizontal_wrapped(|ui|{
                if ui.button("Проверить сейчас").clicked(){
                    team.force=true;
                    team.assembly=true;
                    ctx.request_repaint();
                }
                if busy {ui.label("Ожидание завершения правок");}
                else if team.worker.is_some(){ui.label("Проверка файлов…");}
                else if !team.status.is_empty(){ui.label(&team.status);}
            });
            if ui.checkbox(&mut team.autosave,"Автосохранение моделей в общей папке").changed(){team.timer=None;}
            ui.small("После паузы записываются готовые изменения всех деталей и общих параметров. Без автосохранения используйте Ctrl+S.");
            ui.separator();
            ui.strong(format!("Редактирование · {}",stem(&part)));
            if let Some(owner)=team.external(&part){
                ui.label(RichText::new(format!("Только просмотр · редактирует {owner}")).color(ui.colors().accent));
                ui.small("Просмотр и обновление модели доступны. После освобождения детали правка снова станет доступна.");
            } else {
                let pinned=team.held.get(&part).is_some_and(|g|g.pinned);
                if let Some(g)=team.held.get(&part) {
                    ui.label(format!("Вы редактируете как {}",g.owner()));
                }else {
                    ui.label(format!("Свободна · при правке коллеги увидят имя «{}»",team.identity()));
                }
                ui.horizontal_wrapped(|ui|{
                    if !pinned {pin=ui.button("Закрепить за собой").clicked();}
                    if team.owns(&part){finish=ui.add_enabled(!busy,Button::new("Завершить редактирование")).clicked();}
                });
                if pinned {ui.small("Закреплена до завершения редактирования или закрытия проекта.");}
                else {ui.small("Первая правка блокирует деталь до сохранения или отмены. Закрепите её, чтобы сохранить блокировку между сохранениями.");}
            }
            if !team.held.is_empty() || !team.owners.is_empty(){
                ui.collapsing("Занятые детали",|ui|{
                    for (n,g) in &team.held {ui.label(format!("{} · {} (вы)",n,g.owner()));}
                    for (n,owner) in &team.owners {ui.label(format!("{n} · {owner}"));}
                });
            }
            ui.separator();
            ui.strong("Участники");
            if team.presence.is_none(){
                ui.horizontal_wrapped(|ui|{
                    ui.add(TextEdit::singleline(&mut team.alias).char_limit(40).desired_width(200.).hint_text("Ваше имя или псевдоним"));
                    let valid=!team.alias.trim().is_empty() && !team.alias.chars().any(char::is_control);
                    if ui.add_enabled(valid,Button::new("Показать меня")).clicked(){
                        match Presence::join(&p.root) {
                            Ok(file)=>{ team.presence=Some(file);team.force=true; }
                            Err(e)=>team.problem=e.to_string()
                        }
                    }
                });
                ui.small("Псевдоним заменяет имя учётной записи при следующей блокировке. «Показать меня» также показывает, что вы просматриваете.");
            } else {
                ui.horizontal(|ui|{
                    ui.label(format!("{} · вы",team.alias));
                    if ui.button("Скрыть меня").clicked(){team.presence=None;team.force=true;}
                });
            }
            if team.peers.is_empty() && team.owners.is_empty(){ui.small("Другие участники пока не видны.");}
            for peer in &team.peers {
                ui.horizontal_wrapped(|ui|{
                    ui.strong(&peer.name);
                    ui.label(&peer.part);
                    ui.label(if peer.editing{"Правит"}else{"Просматривает"});
                });
            }
            if !team.problem.is_empty() || !team.conflicts.is_empty(){
                ui.separator();
                if !team.problem.is_empty(){ui.colored_label(ui.visuals().error_fg_color,&team.problem);}
                for name in &team.conflicts {
                    ui.colored_label(ui.visuals().error_fg_color,format!("Другая версия · {name}"));
                }
                ui.label("Местные изменения остаются в этом окне. Можно сохранить их в отдельной копии проекта, затем загрузить общую версию во всех вкладках.");
                copy=ui.add_enabled(!busy,Button::new("Сохранить мою копию и принять общую версию")).clicked();
            }
        });
        team.open = open;
        if pin || finish {
            let result = if pin {
                self.pin_edit()
            } else {
                self.finish_edit()
            };
            self.message = match result {
                Ok(()) if pin => format!("Деталь закреплена за вами · {part}"),
                Ok(()) => format!("Редактирование завершено · {part}"),
                Err(e) => e.to_string(),
            };
        }
        if copy {
            self.message = match self.keep_copy_and_sync() {
                Ok(path) => format!("Открыта общая версия. Ваша копия · {}", path.display()),
                Err(e) => e.to_string(),
            };
        }
    }

    pub(super) fn keep_copy_and_sync(&mut self) -> Result<PathBuf> {
        if self.team_busy() || self.code.dirty() {
            return Err("Сначала завершите операцию и сохраните программу".into());
        }
        let p = self.folder.as_ref().ok_or("Нет проекта")?;
        let source = p.root.clone();
        let edits = self.session_edits()?;
        let snapshot = tempfile::Builder::new()
            .prefix("Моя копия-")
            .tempdir_in(&source)?;
        let folder = snapshot.path().join("Проект");
        session::materialize(&source, &folder, edits)?;
        let kept = snapshot.keep().join("Проект");
        let target = if regular(Path::new(&self.path)) {
            self.path.clone()
        } else {
            source.join(INDEX).display().to_string()
        };
        self.load_workspace(&target, &target)
            .map_err(|e| format!("Копия сохранена в {} · {e}", kept.display()))?;
        Ok(kept)
    }
}
