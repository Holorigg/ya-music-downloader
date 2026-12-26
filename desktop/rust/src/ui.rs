use super::*;
fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn space() -> Div {
    div().flex_1()
}
fn title(t: impl Into<SharedString>, n: f32) -> Div {
    div()
        .text_size(px(n))
        .font_weight(FontWeight::SEMIBOLD)
        .child(t.into())
}
fn hint(t: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .flex_shrink_0()
        .opacity(0.72)
        .truncate()
        .child(t.into())
}
fn icon(t: &'static str, n: f32) -> Div {
    div()
        .font_family("Segoe Fluent Icons")
        .text_size(px(n))
        .child(t)
}
fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60000, ms / 1000 % 60)
}
fn mix(a: u32, b: u32, k: f32) -> u32 {
    [0, 8, 16].iter().fold(0, |v, i| {
        v | ((((a >> i) & 255) as f32 * (1. - k) + ((b >> i) & 255) as f32 * k) as u32) << i
    })
}
fn gradient(a: u32, b: u32) -> Background {
    linear_gradient(
        120.,
        linear_color_stop(rgb(a), 0.),
        linear_color_stop(rgb(b), 1.),
    )
}
type Cx<'a> = Context<'a, Music>;
fn click(
    cx: &mut Cx,
    id: impl Into<ElementId>,
    f: impl Fn(&mut Music, &mut Window, &mut Cx) -> Res<()> + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .flex_shrink_0()
        .cursor_pointer()
        .rounded(px(7.))
        .hover(|d| d.bg(rgba(0x88888832)))
        .on_click(cx.listener(move |v, _, w, cx| {
            cx.stop_propagation();
            if let Err(e) = f(v, w, cx) {
                v.msg = files::safe(&e)
            }
            cx.notify()
        }))
}
fn btn(cx: &mut Cx, t: &'static str, f: impl Fn(&mut Music) -> Res<()> + 'static) -> Stateful<Div> {
    click(cx, t, move |v, _, _| f(v))
        .px_3()
        .h(px(36.))
        .justify_center()
        .text_size(px(14.))
        .bg(rgba(0x97979725))
        .child(t)
}
fn glyph(
    cx: &mut Cx,
    t: &'static str,
    f: impl Fn(&mut Music, &mut Window) -> Res<()> + 'static,
) -> Stateful<Div> {
    click(cx, t, move |v, w, _| f(v, w))
        .size(px(34.))
        .justify_center()
        .child(icon(t, 16.))
}
fn art(s: &Song, n: f32) -> Div {
    let a = 0x594969
        + ((s
            .id
            .bytes()
            .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)))
            & 0x6a4434);
    let d = row()
        .size(px(n))
        .justify_center()
        .overflow_hidden()
        .flex_shrink_0()
        .rounded(px((n / 8.).clamp(5., 14.)))
        .bg(gradient(a, 0x292635));
    if s.cover.is_file() {
        d.child(
            img(s.cover.clone())
                .size_full()
                .rounded(px((n / 8.).clamp(5., 14.)))
                .object_fit(ObjectFit::Cover),
        )
    } else {
        d.text_color(rgb(0xeee6ef))
            .child(icon("\u{e8d6}", n * 0.36))
    }
}
impl Music {
    fn accent(&self) -> Rgba {
        rgb(mix(
            self.tint,
            if self.light { 0x960c47 } else { 0xff99ba },
            0.55,
        ))
    }
    fn header(&self, w: &Window, cx: &mut Cx) -> Div {
        let width = f32::from(w.viewport_size().width);
        let mut h = row().h(px(48.)).px_2().gap_1().flex_shrink_0();
        h = h.child(
            click(cx, "home", |v, _, _| {
                v.go(Page::Home);
                Ok(())
            })
            .px_2()
            .gap_2()
            .h(px(34.))
            .child(icon("\u{e189}", 22.).text_color(self.accent()))
            .when(width >= 940., |d| d.child(title("Моя музыка", 16.))),
        );
        if !self.mini {
            for (i, (page, t, g)) in [
                (Page::Home, "Главная", "\u{e80f}"),
                (Page::Library, "Библиотека", "\u{e8f1}"),
                (Page::Stats, "Статистика", "\u{e9d2}"),
                (Page::Online, "Яндекс Музыка", "\u{e774}"),
            ]
            .into_iter()
            .enumerate()
            {
                let active = page == self.page;
                h = h.child(
                    click(cx, ("nav", i), move |v, _, _| {
                        v.go(page);
                        Ok(())
                    })
                    .h(px(36.))
                    .px_2()
                    .opacity(if active { 1. } else { 0.65 })
                    .when(active, |d| {
                        d.border_b_2()
                            .border_color(self.accent())
                            .relative()
                            .top(px(-2. * (1. - ease(self.motion.page, 0.24))))
                    })
                    .when_else(
                        width > 875.,
                        |d| d.child(title(t, 14.)),
                        |d| d.child(icon(g, 16.)),
                    ),
                );
            }
            h = h.child(drag_space()).child(
                click(cx, "search", |v, _, _| {
                    if v.page != Page::Online {
                        v.go(Page::Library);
                    }
                    v.typing = true;
                    Ok(())
                })
                .h(px(32.))
                .w(px((width - 842.).clamp(120., 390.)))
                .gap_2()
                .px_3()
                .bg(rgba(0x99999925))
                .border_1()
                .border_color(if self.typing {
                    self.accent()
                } else {
                    rgba(0x99999932)
                })
                .child(icon("\u{e721}", 14.))
                .child(div().min_w_0().flex_1().truncate().child(
                    if self.query.is_empty() && !self.typing {
                        hint(if self.page == Page::Online {
                            "Поиск в Яндекс Музыке"
                        } else {
                            "Поиск по библиотеке"
                        })
                    } else {
                        div().child(format!(
                            "{}{}",
                            self.query,
                            if self.typing { "│" } else { "" }
                        ))
                    },
                ))
                .when(!self.query.is_empty(), |d| {
                    d.child(
                        click(cx, "clear", |v, _, _| {
                            v.query.clear();
                            v.filter();
                            Ok(())
                        })
                        .child(icon("\u{e711}", 12.)),
                    )
                })
                .when(self.query.is_empty() && width > 1000., |d| {
                    d.child(hint(if self.page == Page::Online {
                        "Ctrl K"
                    } else {
                        "Ctrl F"
                    }))
                }),
            );
        }
        h = h.child(drag_space());
        if !self.mini {
            h = h
                .child(glyph(cx, "\u{e77b}", |v, _| {
                    v.go(Page::Account);
                    Ok(())
                }))
                .child(
                    glyph(cx, "\u{e713}", |v, _| {
                        v.go(Page::Settings);
                        Ok(())
                    })
                    .when(self.update.pending(), |d| d.text_color(self.accent())),
                );
        }
        h.child(glyph(cx, "\u{e8a7}", |v, w| {
            if !v.mini {
                v.normal_size = w.viewport_size();
            }
            v.mini = !v.mini;
            w.resize(if v.mini {
                size(px(530.), px(146.))
            } else {
                v.normal_size
            });
            Ok(())
        }))
        .child(glyph(cx, "\u{e921}", |_, w| {
            w.minimize_window();
            Ok(())
        }))
        .child(glyph(cx, "\u{e922}", |v, w| {
            v.mini = false;
            w.zoom_window();
            Ok(())
        }))
        .child(glyph(cx, "\u{e8bb}", |v, w| {
            if v.job.is_some() {
                v.closing = true;
                v.cancel.store(true, Ordering::Relaxed)
            } else {
                w.remove_window()
            }
            Ok(())
        }))
    }
    fn track(&self, i: usize, compact: bool, cx: &mut Cx) -> Stateful<Div> {
        let s = &self.rows[i];
        let current = self.p.song.as_ref().is_some_and(|v| v.id == s.id);
        let mut t = click(cx, ("track", i), move |v, _, _| v.play(i))
            .w_full()
            .h(px(if compact { 58. } else { 62. }))
            .px_2()
            .gap_3()
            .child(art(s, 42.))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        title(s.title.clone(), 14.)
                            .truncate()
                            .when(current, |d| d.text_color(self.accent())),
                    )
                    .child(hint(if s.album.is_empty() {
                        s.artist.clone()
                    } else {
                        format!("{}  ·  {}", s.artist, s.album)
                    })),
            );
        if !s.saved() {
            t = t.child(hint(match s.status.as_str() {
                "failed" => "Ошибка",
                "unavailable" => "Недоступен",
                _ => "В очереди",
            }))
        }
        if current && self.p.playing() {
            t = t.child(icon("\u{e995}", 16.).text_color(self.accent()))
        }
        t = t.child(hint(clock(s.ms)));
        if !compact {
            if !s.liked {
                t = t.child(
                    click(cx, ("hide", i), move |v, _, _| {
                        v.hide(vec![v.rows[i].id.clone()])
                    })
                    .p_2()
                    .child(icon("\u{e711}", 13.)),
                )
            }
            t = t.child(
                click(cx, ("details", i), move |v, _, _| {
                    v.selected = i;
                    v.go(Page::Details);
                    Ok(())
                })
                .p_2()
                .child(icon("\u{e712}", 16.)),
            );
        }
        t
    }
    fn home(&self, width: f32, cx: &mut Cx) -> AnyElement {
        let mut d = col()
            .id("front")
            .size_full()
            .overflow_y_scroll()
            .p(px(28.))
            .gap_5();
        let sync = btn(cx, "Синхронизировать", |v| {
            v.sync(false);
            Ok(())
        });
        d = d.child(
            row()
                .child(title("Главная", 30.))
                .child(space())
                .child(sync),
        );
        let mut recent: Vec<usize> = self
            .history
            .iter()
            .take(24)
            .filter_map(|(id, _)| self.rows.iter().position(|r| &r.id == id && r.saved()))
            .collect();
        let played = !recent.is_empty();
        if !played {
            recent = self
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.saved() && r.liked)
                .map(|(i, _)| i)
                .take(24)
                .collect()
        }
        if recent.is_empty() {
            return d
                .child(
                    col()
                        .flex_1()
                        .justify_center()
                        .items_center()
                        .gap_4()
                        .child(icon("\u{e8d6}", 64.).text_color(self.accent()))
                        .child(title("Ваша музыка на компьютере", 24.))
                        .child(hint(
                            "Подключите Яндекс Музыку и выберите папку для избранного",
                        ))
                        .child(btn(cx, "Открыть аккаунт", |v| {
                            v.go(Page::Account);
                            Ok(())
                        }))
                        .child(btn(cx, "Выбрать папку", |v| {
                            v.go(Page::Settings);
                            Ok(())
                        })),
                )
                .into_any_element();
        }
        let n = (width / 7.6).clamp(124., 180.);
        let partial = played && recent.len() < 7;
        if partial {
            for (i, r) in self.rows.iter().enumerate() {
                if r.saved() && r.liked && !recent.contains(&i) {
                    recent.push(i)
                }
                if recent.len() == 12 {
                    break;
                }
            }
        }
        let mut cards = row()
            .id("covers")
            .track_scroll(&self.cards)
            .on_scroll_wheel(cx.listener(|v, _, _, _| v.motion.slide = None))
            .pt(px(4.))
            .justify_start()
            .w_full()
            .overflow_x_scroll()
            .flex_shrink_0()
            .gap(px(4.));
        for i in recent {
            let s = &self.rows[i];
            let level = self.motion.cards.get(&i).copied().unwrap_or(0.);
            let is_current = self.p.song.as_ref().is_some_and(|song| song.id == s.id);
            cards = cards.child(
                col()
                    .id(("card", i))
                    .cursor_pointer()
                    .flex_shrink_0()
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Err(e) = v.play(i) {
                            v.msg = files::safe(&e)
                        }
                        cx.notify()
                    }))
                    .on_hover(cx.listener(move |v, on: &bool, _, cx| {
                        if *on {
                            v.motion.hover = Some(i)
                        } else if v.motion.hover == Some(i) {
                            v.motion.hover = None
                        }
                        cx.notify()
                    }))
                    .rounded(px(18.))
                    .p(px(10.))
                    .relative()
                    .top(px(-3. * level))
                    .bg(rgba(
                        if self.light { 0x25183000 } else { 0xffffff00 }
                            | ((level * 30.) as u32 + if is_current { 12 } else { 0 }),
                    ))
                    .border_1()
                    .border_color(if is_current { self.accent() } else { rgba(0) })
                    .items_start()
                    .w(px(n + 22.))
                    .gap_1()
                    .child(art(s, n))
                    .child(title(s.title.clone(), 14.).w_full().mt_1().truncate())
                    .child(hint(s.artist.clone()).w_full()),
            )
        }
        let mut heading = row()
            .child(title(
                if partial {
                    "Слушать дальше"
                } else if played {
                    "Недавно слушали"
                } else {
                    "Избранное"
                },
                20.,
            ))
            .child(space());
        for (dir, key) in [(1., "\u{e76b}"), (-1., "\u{e76c}")] {
            heading = heading.child(glyph(cx, key, move |v, _| {
                v.motion.slide = Some(
                    v.motion
                        .slide
                        .unwrap_or_else(|| f32::from(v.cards.offset().x))
                        + dir * (n + 26.) * 2.,
                );
                Ok(())
            }))
        }
        d = d.child(heading).child(cards);
        let mut tracks: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.liked && r.saved())
            .map(|(i, _)| i)
            .take(12)
            .collect();
        let columns = if width > 1030. {
            3
        } else if width > 690. {
            2
        } else {
            1
        };
        let mut grid = row().gap_5().items_start();
        let count = tracks.len().div_ceil(columns).max(1);
        for chunk in tracks.chunks_mut(count) {
            let mut c = col().min_w_0().flex_1();
            for &i in chunk.iter() {
                c = c.child(self.track(i, true, cx))
            }
            grid = grid.child(c)
        }
        d.child(
            row()
                .mt_2()
                .child(title("На компьютере", 20.))
                .child(space())
                .child(btn(cx, "Вся библиотека", |v| {
                    v.scope = 1;
                    v.query.clear();
                    v.go(Page::Library);
                    Ok(())
                })),
        )
        .child(grid)
        .into_any_element()
    }
    fn library(&self, cx: &mut Cx) -> AnyElement {
        let mut tabs = row()
            .id("filters")
            .overflow_x_scroll()
            .flex_shrink_0()
            .gap_2();
        for (i, t) in ["Все", "Скачано", "Не скачано", "Архив"]
            .into_iter()
            .enumerate()
        {
            tabs = tabs.child(
                click(cx, ("filter", i), move |v, _, _| {
                    v.scope = i;
                    v.filter();
                    v.scroll = Default::default();
                    Ok(())
                })
                .h(px(32.))
                .px_3()
                .when(self.scope == i, |d| {
                    d.bg(self.accent())
                        .hover(|h| h.bg(self.accent()))
                        .text_color(rgb(if self.light { 0xffffff } else { 0x23151b }))
                })
                .child(t),
            )
        }
        if !self.query.trim().is_empty() {
            tabs = tabs.child(btn(cx, "Искать в Яндексе", |v| {
                let q = v.query.trim().to_owned();
                v.browse(Feed::Search(q, false, 0), true);
                Ok(())
            }))
        }
        if self.scope == 3 && self.rows.iter().any(|r| !r.liked) {
            tabs = tabs.child(space()).child(btn(cx, "Очистить архив", |v| {
                v.hide(
                    v.rows
                        .iter()
                        .filter(|r| !r.liked)
                        .map(|r| r.id.clone())
                        .collect(),
                )
            }))
        }
        let mut d = col()
            .p_5()
            .size_full()
            .gap_3()
            .child(
                row()
                    .gap_3()
                    .child(title("Библиотека", 27.))
                    .child(hint(self.list.len().to_string()))
                    .child(space())
                    .child(glyph(cx, "\u{e8b7}", |v, _| {
                        open::that_detached(text(&v.cfg["destination"]))?;
                        Ok(())
                    }))
                    .child(btn(cx, "Синхронизация", |v| {
                        v.sync(false);
                        Ok(())
                    })),
            )
            .child(tabs);
        if self.list.is_empty() {
            d = d.child(hint(if !self.query.is_empty() {
                "Ничего не найдено"
            } else if self.scope == 3 {
                "Архив пуст"
            } else {
                "Здесь пока нет треков"
            }))
        }
        d.child(
            uniform_list(
                "tracks",
                self.list.len(),
                cx.processor(|v, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|ix| v.list.get(ix).map(|&i| v.track(i, false, cx)))
                        .collect()
                }),
            )
            .track_scroll(&self.scroll)
            .flex_1(),
        )
        .into_any_element()
    }

    fn secondary(&self, width: f32, height: f32, cx: &mut Cx) -> AnyElement {
        let mut d = col()
            .size_full()
            .id("secondary")
            .when_else(
                self.page == Page::Queue,
                |d| d.overflow_hidden(),
                |d| d.overflow_y_scroll(),
            )
            .p_6()
            .gap_4();
        match self.page {
            Page::Settings => {
                d = d
                    .child(title("Настройки", 28.))
                    .child(
                        row()
                            .gap_3()
                            .child(
                                click(cx, "updates", |v, _, cx| {
                                    if v.update.action(v.job.is_some())? {
                                        cx.quit()
                                    }
                                    Ok(())
                                })
                                .px_3()
                                .h(px(36.))
                                .bg(rgba(0x97979725))
                                .child(self.update.button()),
                            )
                            .child(hint(self.update.status())),
                    )
                    .child(title("Папка сохранения", 17.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .opacity(0.8)
                            .child(text(&self.cfg["destination"])),
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(btn(cx, "Изменить папку", |v| {
                                if v.job.is_none() {
                                    v.folder = rfd::FileDialog::new()
                                        .set_directory(text(&v.cfg["destination"]))
                                        .pick_folder()
                                }
                                Ok(())
                            }))
                            .child(btn(cx, "Открыть папку", |v| {
                                let p = PathBuf::from(text(&v.cfg["destination"]));
                                std::fs::create_dir_all(&p)?;
                                open::that_detached(p)?;
                                Ok(())
                            })),
                    );
                if let Some(p) = &self.folder {
                    d = d.child(hint(p.to_string_lossy().to_string())).child(
                        row()
                            .gap_2()
                            .child(btn(cx, "Только новые", |v| {
                                let dir = v.folder.take().unwrap();
                                v.set("destination", json!(dir))
                            }))
                            .child(btn(cx, "Перенести файлы", |v| {
                                let dir = v.folder.take().unwrap();
                                v.p.stop();
                                v.tint = 0xd54d82;
                                v.begin(Task::Move(dir));
                                Ok(())
                            }))
                            .child(btn(cx, "Отмена", |v| {
                                v.folder = None;
                                Ok(())
                            })),
                    );
                }
                d = d.child(title("Оформление", 17.)).child(
                    row().gap_3().children(
                        [
                            ("Тёмная", "dark"),
                            ("Светлая", "light"),
                            ("Как в Windows", "system"),
                        ]
                        .into_iter()
                        .map(|(label, k)| {
                            btn(cx, label, move |v| v.set("theme", json!(k)))
                                .when(self.cfg["theme"] == k, |d| d.text_color(self.accent()))
                        }),
                    ),
                );
                for (key, t) in [
                    ("auto_sync", "Автосинхронизация, пока открыто приложение"),
                    ("wifi_only", "Автоматически только по Wi-Fi"),
                    ("notify_results", "Уведомления об итогах синхронизации"),
                    ("lyrics", "Сохранять тексты песен в TXT и LRC"),
                ] {
                    let on = self.cfg[key] == true;
                    d = d.child(
                        click(cx, key, move |v, _, _| {
                            if key == "auto_sync" && !on && !v.store.0.join(AUTH).is_file() {
                                v.go(Page::Account);
                                return Ok(());
                            }
                            v.set(key, json!(!on))
                        })
                        .py_2()
                        .px_3()
                        .child(t)
                        .child(space())
                        .child(
                            row()
                                .w(px(42.))
                                .h(px(23.))
                                .px(px(3.))
                                .rounded_full()
                                .bg(if on { self.accent() } else { rgba(0x88888866) })
                                .when(on, |d| d.justify_end())
                                .child(div().size(px(17.)).bg(rgb(0xffffff)).rounded_full()),
                        ),
                    );
                }
                d = d
                    .child(
                        row().gap_2().child(hint("Проверять избранное")).children(
                            [("Каждый час", 1), ("Раз в 6 часов", 6), ("Раз в день", 24)]
                                .into_iter()
                                .map(|(label, n)| {
                                    btn(cx, label, move |v| {
                                        v.auto = now() + n * 3600;
                                        v.set("auto_hours", json!(n))
                                    })
                                    .when(self.cfg["auto_hours"] == n, |d| {
                                        d.text_color(self.accent())
                                    })
                                }),
                        ),
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(btn(
                                cx,
                                "Обновить обложки и тексты",
                                |v| {
                                    v.sync(true);
                                    Ok(())
                                },
                            ))
                            .child(btn(cx, "Уведомления Windows", |_| {
                                open::that_detached("ms-settings:notifications")?;
                                Ok(())
                            })),
                    )
                    .child(hint("Моя музыка   ·   2.1.0"));
            }
            Page::Account => {
                let name = text(&self.account["name"]);
                let uid = text(&self.account["uid"]);
                d = d
                    .items_center()
                    .justify_center()
                    .child(icon("\u{e77b}", 56.).text_color(self.accent()))
                    .child(title(
                        if name.is_empty() {
                            "Аккаунт Яндекса".to_owned()
                        } else {
                            name
                        },
                        28.,
                    ))
                    .child(hint(if uid.is_empty() {
                        "Авторизация откроется на сайте Яндекса".to_owned()
                    } else {
                        format!("Подключено   ·   {uid}")
                    }));
                if self.poll > 0 {
                    d = d.child(title(text(&self.device["user_code"]), 32.)).child(
                        row()
                            .gap_3()
                            .child(
                                click(cx, "copy", |v, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text(
                                        &v.device["user_code"],
                                    )));
                                    Ok(())
                                })
                                .p_2()
                                .child("Скопировать код"),
                            )
                            .child(btn(cx, "Открыть Яндекс", |v| {
                                open::that_detached(service::device_url(&v.device)?)?;
                                Ok(())
                            }))
                            .child(btn(cx, "Проверить вход", |v| {
                                v.begin(Task::Poll);
                                Ok(())
                            })),
                    );
                }
                d = d
                    .child(btn(cx, "Войти через Яндекс", |v| {
                        v.begin(Task::Login);
                        Ok(())
                    }))
                    .child(
                        click(cx, "token", |v, _, cx| {
                            let t = cx
                                .read_from_clipboard()
                                .and_then(|i| i.text())
                                .unwrap_or_default();
                            let t=t.trim();
 if t.len()<16||t.len()>4096||!t.bytes().all(|b|b.is_ascii_alphanumeric()||b"-._~+/=".contains(&b)){
 v.msg="Скопируйте только токен Яндекса без пробелов".into();
 }else if rfd::MessageDialog::new().set_title("Вход в Яндекс").set_description("Отправить токен из буфера обмена в Яндекс Музыку для проверки аккаунта?").set_buttons(rfd::MessageButtons::OkCancel).show()==rfd::MessageDialogResult::Ok{
 v.begin(Task::Token(t.to_owned()));
 }
                            Ok(())
                        })
                        .p_2()
                        .child(hint("Вставить токен из буфера обмена")),
                    );
            }
            Page::Stats => {
                d = d.child(title("Статистика", 28.)).child(
                    row().gap_6().children(
                        [
                            (
                                self.rows.iter().filter(|r| r.saved()).count() as u64,
                                "Скачано",
                            ),
                            (self.history.iter().map(|v| v.1).sum(), "Прослушиваний"),
                            (self.history.len() as u64, "Разных треков"),
                        ]
                        .into_iter()
                        .map(|(n, t)| {
                            col()
                                .flex_1()
                                .gap_2()
                                .p_4()
                                .rounded_lg()
                                .bg(rgba(0x9999991a))
                                .child(title(n.to_string(), 34.).text_color(self.accent()))
                                .child(hint(t))
                        }),
                    ),
                );
                let mut top = self.history.clone();
                top.sort_by_key(|v| std::cmp::Reverse(v.1));
                d = d.child(title("Чаще всего", 18.));
                if top.is_empty() {
                    d = d.child(hint("Здесь появятся треки после первого прослушивания"))
                }
                for (id, n) in top.iter().take(20) {
                    if let Some(i) = self.rows.iter().position(|r| r.id == *id) {
                        d = d.child(
                            row()
                                .gap_4()
                                .child(title(n.to_string(), 18.))
                                .child(div().flex_1().min_w_0().child(self.track(i, true, cx))),
                        )
                    }
                }
            }
            Page::Queue => {
                d = d.child(title("Очередь", 27.));
                if self.p.song.is_none() {
                    d = d.child(hint("Включите песню в библиотеке"))
                }
                let n = self.p.queue.order.len().saturating_sub(self.p.queue.index);
                let index: std::collections::HashMap<String, usize> = self
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (r.id.clone(), i))
                    .collect();
                d = d.child(
                    uniform_list(
                        "queue",
                        n,
                        cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
                            range
                                .map(|pos| {
                                    let idx = v.p.queue.index + pos;
                                    let mut line = row().w_full().gap_2().h(px(60.));
                                    if let Some(i) =
                                        v.p.queue.order.get(idx).and_then(|id| index.get(id))
                                    {
                                        line = line.child(
                                            div().flex_1().min_w_0().child(v.track(*i, true, cx)),
                                        );
                                        if pos > 1 {
                                            line = line.child(
                                                click(cx, ("up", idx), move |v, _, _| {
                                                    v.p.queue.order.swap(idx - 1, idx);
                                                    Ok(())
                                                })
                                                .p_2()
                                                .child(icon("\u{e74a}", 15.)),
                                            )
                                        }
                                        if pos > 0 && pos + 1 < n {
                                            line = line.child(
                                                click(cx, ("down", idx), move |v, _, _| {
                                                    v.p.queue.order.swap(idx, idx + 1);
                                                    Ok(())
                                                })
                                                .p_2()
                                                .child(icon("\u{e74b}", 15.)),
                                            )
                                        }
                                    }
                                    line
                                })
                                .collect()
                        }),
                    )
                    .flex_1(),
                )
            }
            Page::Details | Page::Stage => {
                let details = self.page == Page::Details;
                let song = if details {
                    self.rows.get(self.selected)
                } else {
                    self.p.song.as_ref()
                };
                let Some(s) = song else {
                    return d.child(title("Выберите трек", 22.)).into_any_element();
                };
                let current = self.p.song.as_ref().is_some_and(|x| x.id == s.id);
                d = d.child(
                    row()
                        .child(btn(cx, "Назад", |v| {
                            v.go(v.previous);
                            Ok(())
                        }))
                        .child(space())
                        .child(glyph(cx, "\u{e740}", |_, w| {
                            w.toggle_fullscreen();
                            Ok(())
                        })),
                );
                let mut left = col()
                    .relative()
                    .top(px(if current {
                        12. * (1. - ease(self.motion.track, 0.42))
                    } else {
                        0.
                    }))
                    .opacity(if current {
                        0.45 + 0.55 * ease(self.motion.track, 0.42)
                    } else {
                        1.
                    })
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .min_w_0()
                    .child(art(s, (width * 0.29).clamp(150., 340.)))
                    .child(title(s.title.clone(), 24.).text_center())
                    .child(hint(s.artist.clone()))
                    .child(hint(format!("{}  {}", s.album, s.year)));
                if s.saved() {
                    let path = s.path.clone();
                    let mut actions = row().gap_2();
                    if details {
                        actions = actions.child(btn(
                            cx,
                            if current && self.p.playing() {
                                "Пауза"
                            } else {
                                "Слушать"
                            },
                            |v| v.play(v.selected),
                        ))
                    }
                    left = left.child(actions.child(btn(cx, "В плеере", move |v| {
                        if path
                            .extension()
                            .is_some_and(|x| x.eq_ignore_ascii_case("mp3"))
                        {
                            open::that_detached(&path)?;
                            if v.p.playing() {
                                v.p.toggle()?
                            }
                        }
                        Ok(())
                    })));
                } else {
                    left = left
                        .child(hint(if s.error.is_empty() {
                            "Трек пока не скачан".to_owned()
                        } else {
                            s.error.clone()
                        }))
                        .child(btn(cx, "Повторить", |v| {
                            v.sync(false);
                            Ok(())
                        }))
                }
                if details && !s.liked {
                    left = left.child(btn(cx, "Убрать из архива", |v| {
                        v.hide(vec![v.rows[v.selected].id.clone()])
                    }))
                }
                let timeline = if current {
                    &self.timeline
                } else {
                    &timeline::Timeline::read(s, &self.store)
                };
                let mut body = row().flex_1().min_h_0().gap_6().child(left);
                if !timeline.rows.is_empty() {
                    let pos = self.p.ms();
                    let active = if current { self.motion.active } else { None };
                    let transition = ease(self.motion.line_change, 0.34);
                    let mut right = col().flex_1().min_w_0().h_full().gap_2();
                    let mut tools = row().flex_shrink_0().gap_2().h(px(36.));
                    if current && Instant::now() < self.motion.manual_until {
                        tools = tools.child(btn(cx, "К текущей строке", |v| {
                            v.motion.follow();
                            Ok(())
                        }));
                    } else if timeline.estimated || !timeline.anchors.is_empty() {
                        tools = tools.child(hint(if timeline.anchors.is_empty() {
                            "Примерное время"
                        } else {
                            "Свои метки"
                        }));
                    } else {
                        tools = tools.child(hint("Синхронный текст"))
                    }
                    if current {
                        tools = tools.child(space());
                        if !timeline.anchors.is_empty() {
                            tools = tools.child(btn(cx, "Сбросить", |v| v.align(None)))
                        }
                        if width > 1000. && self.motion.manual_until <= Instant::now() {
                            tools = tools.child(hint("Shift + клик  ·  отметить время"))
                        }
                    }
                    let padding = ((height - 335.) * 0.43).max(40.);
                    let mut words = col()
                        .id("words")
                        .min_h_0()
                        .flex_1()
                        .when(current, |d| d.track_scroll(&self.words))
                        .on_scroll_wheel(cx.listener(|v, _, _, cx| {
                            v.motion.manual = true;
                            v.motion.manual_until = Instant::now() + Duration::from_secs(4);
                            cx.notify()
                        }))
                        .overflow_y_scroll()
                        .gap_2()
                        .pt(px(padding))
                        .pb(px(padding * 1.6));
                    for (i, line) in timeline.rows.iter().enumerate() {
                        let ms = line.start;
                        let level = if active == Some(i) {
                            transition
                        } else if current && self.motion.previous == Some(i) {
                            1. - transition
                        } else {
                            0.
                        };
                        let distance = active.unwrap_or(0).abs_diff(i);
                        let base = if !current {
                            0.82
                        } else {
                            (0.62 - 0.085 * distance as f32).max(0.32)
                        };
                        let edge = if current {
                            self.words.bounds_for_item(i).map_or(1., |bounds| {
                                let view = self.words.bounds();
                                let y =
                                    bounds.top() + self.words.offset().y + bounds.size.height * 0.5;
                                let depth = f32::from((y - view.top()).min(view.bottom() - y));
                                (depth / 46.).clamp(0., 1.)
                            })
                        } else {
                            1.
                        };
                        let mut label = StyledText::new(line.text.clone());
                        if active == Some(i) {
                            let end = timeline.rows.get(i + 1).map_or(s.ms, |l| l.start);
                            let byte = line.fill(pos, end, timeline.base[i]);
                            if byte > 0 {
                                label = label.with_highlights([(
                                    0..byte,
                                    HighlightStyle {
                                        color: Some(rgb_to_hsla(self.accent())),
                                        ..Default::default()
                                    },
                                )])
                            }
                        }
                        words = words.child(
                            row()
                                .id(("lyric", i))
                                .cursor_pointer()
                                .flex_shrink_0()
                                .rounded_lg()
                                .hover(|d| d.bg(rgba(0x99999924)).opacity(1.))
                                .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                                    let action = (|| -> Res<()> {
                                        if !current {
                                            v.play(v.selected)?
                                        }
                                        v.motion.follow();
                                        if e.modifiers().shift {
                                            v.align(Some(i))
                                        } else {
                                            v.p.seek(ms)
                                        }
                                    })();
                                    if let Err(e) = action {
                                        v.msg = files::safe(&e)
                                    }
                                    cx.notify()
                                }))
                                .opacity(edge * (base + (1. - base) * level))
                                .py_3()
                                .pl(px(8. + 9. * level))
                                .pr_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(if details {
                                            19.
                                        } else if width > 1150. {
                                            28.
                                        } else {
                                            24.
                                        }))
                                        .font_weight(FontWeight::BOLD)
                                        .child(label),
                                ),
                        )
                    }
                    right = right.child(tools).child(words);
                    body = body.child(right)
                }
                d = d.child(body)
            }
            _ => {}
        }
        d.into_any_element()
    }

    fn bar(&self, width: f32, cx: &mut Cx) -> Div {
        let p = &self.p;
        let compact = width < 790. || self.mini;
        let central = if compact {
            212.
        } else {
            (width * 0.39).clamp(280., 530.)
        };
        let mut meta = click(cx, "playing", |v, _, _| {
            if v.p.song.is_some() {
                v.go(if v.page == Page::Stage {
                    v.previous
                } else {
                    Page::Stage
                })
            } else {
                v.go(Page::Library)
            }
            Ok(())
        })
        .flex_1()
        .min_w_0()
        .gap_3();
        if let Some(s) = &p.song {
            meta = meta.child(art(s, 52.)).child(
                col()
                    .min_w_0()
                    .gap_1()
                    .child(title(s.title.clone(), 14.).truncate())
                    .child(hint(s.artist.clone())),
            )
        } else {
            meta = meta
                .child(icon("\u{e8d6}", 22.))
                .child(hint("Выберите трек"))
        }
        let buttons = row()
            .justify_center()
            .gap_2()
            .child(
                glyph(cx, "\u{e8b1}", |v, _| {
                    v.p.queue.shuffle = !v.p.queue.shuffle;
                    if let Some(s) = &v.p.song {
                        v.p.queue.reset(&s.id)
                    }
                    v.set("playback_shuffle", json!(v.p.queue.shuffle))
                })
                .when(p.queue.shuffle, |d| d.text_color(self.accent())),
            )
            .child(glyph(cx, "\u{e892}", |v, _| v.advance(true, false)))
            .child(
                row()
                    .id("play-pause")
                    .justify_center()
                    .cursor_pointer()
                    .flex_shrink_0()
                    .on_click(cx.listener(|v, _, _, cx| {
                        if let Err(e) = v.toggle() {
                            v.msg = files::safe(&e)
                        }
                        cx.notify()
                    }))
                    .hover(|d| {
                        d.bg(rgb(mix(
                            self.tint,
                            if self.light { 0x960c47 } else { 0xff99ba },
                            0.88,
                        )))
                    })
                    .child(icon(if p.playing() { "\u{e769}" } else { "\u{e768}" }, 16.))
                    .size(px(42.))
                    .rounded_full()
                    .bg(self.accent())
                    .text_color(rgb(if self.light { 0xffffff } else { 0x23151b })),
            )
            .child(glyph(cx, "\u{e893}", |v, _| v.advance(false, false)))
            .child(
                glyph(
                    cx,
                    if p.queue.repeat == 2 {
                        "\u{e8ed}"
                    } else {
                        "\u{e8ee}"
                    },
                    |v, _| {
                        v.p.queue.repeat = (v.p.queue.repeat + 1) % 3;
                        v.set("playback_repeat", json!(v.p.queue.repeat))
                    },
                )
                .when(p.queue.repeat > 0, |d| d.text_color(self.accent())),
            );
        let pos = p.ms();
        let duration = p.duration().max(1);
        let bar_width = central - 92.;
        let seek = row()
            .id("seek")
            .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) && v.p.song.is_some() {
                    let ratio =
                        ((f32::from(e.position.x) - width * 0.5) / bar_width + 0.5).clamp(0., 1.);
                    let pos = (duration as f32 * ratio) as u64;
                    if v.p.ms().abs_diff(pos) > 500 {
                        if let Err(err) = v.p.seek(pos) {
                            v.msg = files::safe(&err)
                        }
                        cx.notify()
                    }
                }
            }))
            .w(px(bar_width))
            .h(px(18.))
            .cursor_pointer()
            .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                let ratio =
                    ((f32::from(e.position().x) - width * 0.5) / bar_width + 0.5).clamp(0., 1.);
                if let Err(err) = v.p.seek((duration as f32 * ratio) as u64) {
                    v.msg = files::safe(&err)
                }
                cx.notify()
            }))
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(rgba(0x99999955))
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(self.accent())
                            .w(relative((pos as f32 / duration as f32).min(1.))),
                    ),
            );
        let center = col()
            .w(px(central))
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .child(buttons)
            .child(
                row()
                    .gap_2()
                    .child(hint(clock(pos)).text_size(px(11.)))
                    .child(seek)
                    .child(hint(clock(duration)).text_size(px(11.))),
            );
        let mut end = row().flex_1().min_w_0().justify_end();
        if !compact {
            end = end
                .child(glyph(cx, "\u{e8d2}", |v, _| {
                    v.go(Page::Stage);
                    Ok(())
                }))
                .child(glyph(cx, "\u{e8fd}", |v, _| {
                    v.go(Page::Queue);
                    Ok(())
                }));
        }
        let mut audio = row()
            .id("volume-controls")
            .relative()
            .on_hover(cx.listener(|v, on: &bool, _, cx| {
                v.volume_hover = *on;
                cx.notify()
            }))
            .child(glyph(
                cx,
                if self.p.muted { "\u{e74f}" } else { "\u{e767}" },
                |v, _| {
                    v.p.muted = !v.p.muted;
                    if let Some(s) = &v.p.sink {
                        s.set_volume(if v.p.muted { 0. } else { v.p.volume })
                    }
                    Ok(())
                },
            ));
        if !compact {
            let vw = if width > 940. { 94. } else { 55. };
            audio = audio.child(
                row()
                    .id("volume")
                    .on_mouse_move(cx.listener(move |v, e: &MouseMoveEvent, _, cx| {
                        if e.pressed_button == Some(MouseButton::Left) {
                            let ratio =
                                ((f32::from(e.position.x) - width + 58. + vw) / vw).clamp(0., 1.);
                            v.p.volume = ratio;
                            v.p.muted = false;
                            if let Some(s) = &v.p.sink {
                                s.set_volume(ratio)
                            }
                            cx.notify()
                        }
                    }))
                    .w(px(vw))
                    .h(px(22.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                        let ratio =
                            ((f32::from(e.position().x) - width + 58. + vw) / vw).clamp(0., 1.);
                        v.p.volume = ratio;
                        v.p.muted = false;
                        if let Some(s) = &v.p.sink {
                            s.set_volume(ratio)
                        }
                        if let Err(e) = v.set("volume", json!((ratio * 100.).round() as u32)) {
                            v.msg = files::safe(&e)
                        }
                        cx.notify()
                    }))
                    .child(
                        div()
                            .h(px(4.))
                            .w_full()
                            .rounded_full()
                            .bg(rgba(0x99999955))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(self.accent())
                                    .w(relative(if self.p.muted { 0. } else { p.volume })),
                            ),
                    ),
            );
        }
        if self.volume_hover {
            audio = audio.child(
                div()
                    .absolute()
                    .top(px(-19.))
                    .left_0()
                    .w_full()
                    .text_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!(
                        "{}%",
                        if p.muted {
                            0
                        } else {
                            (p.volume * 100.).round() as u32
                        }
                    )),
            )
        }
        end = end.child(audio).child(glyph(cx, "\u{e71a}", |v, _| {
            v.p.stop();
            v.tint = 0xd54d82;
            if v.page == Page::Stage {
                v.go(Page::Library)
            }
            Ok(())
        }));
        row()
            .w_full()
            .h(px(84.))
            .flex_shrink_0()
            .px_4()
            .rounded(px(12.))
            .bg(rgba(if self.light { 0xffffff99 } else { 0x100f1599 }))
            .child(meta)
            .child(center)
            .child(end)
    }
}
impl Render for Music {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        self.animate(w);
        self.light = self.cfg["theme"] == "light"
            || self.cfg["theme"] == "system"
                && matches!(
                    w.appearance(),
                    WindowAppearance::Light | WindowAppearance::VibrantLight
                );
        let width = f32::from(w.viewport_size().width);
        let base = if self.light { 0xf6f5f9 } else { 0x1d1b25 };
        let color = if self.light { 0x201c24 } else { 0xfbf8fc };
        let tint = mix(
            self.motion.previous_tint,
            self.tint,
            ease(self.motion.track, 0.62),
        );
        let bg = gradient(
            mix(base, tint, 0.12),
            mix(base, tint, if self.light { 0.23 } else { 0.39 }),
        );
        let mut root = col()
            .id("window")
            .size_full()
            .bg(bg)
            .font_family("Segoe UI")
            .text_size(px(14.))
            .text_color(rgb(color))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|v, e, w, cx| {
                if let Err(err) = v.key(e, w, cx) {
                    v.msg = files::safe(&err)
                }
                cx.notify()
            }))
            .child(self.header(w, cx));
        let mut inner = col().px_2().pb_2().gap_2().flex_1().min_h_0();
        if !self.mini && f32::from(w.viewport_size().height) > 220. {
            let body = match self.page {
                Page::Online => self.online_view(cx),
                Page::Library => self.library(cx),
                Page::Home => self.home(width, cx),
                _ => self.secondary(width, f32::from(w.viewport_size().height), cx),
            };
            inner = inner.child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgba(0x93939322))
                    .bg(rgba(if self.light { 0xffffff55 } else { 0x201c282f }))
                    .child(
                        div()
                            .size_full()
                            .relative()
                            .top(px(8. * (1. - ease(self.motion.page, 0.22))))
                            .opacity(0.35 + 0.65 * ease(self.motion.page, 0.22))
                            .child(body),
                    ),
            );
            if !self.notice.is_empty() || !self.msg.is_empty() {
                let busy = self.job.is_some();
                let mut snack = row()
                    .flex_shrink_0()
                    .px_4()
                    .gap_2()
                    .h(px(42.))
                    .bg(rgba(0x99999922))
                    .rounded_lg()
                    .child(div().flex_1().truncate().child(if self.closing {
                        "Сохраняем прогресс…".into()
                    } else if busy {
                        self.notice.clone()
                    } else {
                        self.msg.clone()
                    }));
                if !self.undo.is_empty() && !busy {
                    snack = snack.child(btn(cx, "Вернуть", |v| {
                        v.store.hide(&v.undo, false)?;
                        v.undo.clear();
                        v.msg.clear();
                        v.reload()
                    }))
                }
                inner = inner.child(snack.child(btn(
                    cx,
                    if busy {
                        "Остановить"
                    } else {
                        "Закрыть"
                    },
                    |v| {
                        if v.job.is_some() {
                            v.cancel.store(true, Ordering::Relaxed)
                        } else {
                            v.msg.clear();
                            v.undo.clear()
                        }
                        Ok(())
                    },
                )))
            }
        }
        inner = inner.child(self.bar(width, cx));
        root = root.child(inner);
        root
    }
}

use std::time::Instant;

pub struct Motion {
    page: Instant,
    track: Instant,
    previous_tint: u32,
    frame: Instant,
    hover: Option<usize>,
    cards: std::collections::HashMap<usize, f32>,
    active: Option<usize>,
    previous: Option<usize>,
    line_change: Instant,
    manual_until: Instant,
    manual: bool,
    slide: Option<f32>,
    last_ms: u64,
}
impl Default for Motion {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            page: now,
            track: now,
            previous_tint: 0xd54d82,
            frame: now,
            hover: None,
            cards: Default::default(),
            active: None,
            previous: None,
            line_change: now,
            manual_until: now,
            manual: false,
            slide: None,
            last_ms: 0,
        }
    }
}
fn ease(start: Instant, duration: f32) -> f32 {
    let x = (start.elapsed().as_secs_f32() / duration).min(1.);
    1. - (1. - x).powi(3)
}
fn drag_space() -> Div {
    space()
        .h_full()
        .on_mouse_down(MouseButton::Left, |e, w, _| {
            if e.click_count == 2 {
                w.zoom_window()
            } else {
                w.start_window_move()
            }
        })
}
impl Motion {
    pub fn enter(&mut self) {
        self.page = Instant::now();
        self.hover = None;
        self.cards.clear();
        self.follow();
        self.slide = None;
    }
    pub fn resume_due(&mut self) -> bool {
        if self.manual && Instant::now() >= self.manual_until {
            self.manual = false;
            true
        } else {
            false
        }
    }
    pub fn follow(&mut self) {
        self.manual = false;
        self.manual_until = Instant::now()
    }
    pub fn track(&mut self, tint: u32) {
        self.previous_tint = tint;
        self.track = Instant::now();
        self.active = None;
        self.previous = None;
        self.follow();
        self.last_ms = 0;
    }
}
impl Music {
    fn animate(&mut self, w: &mut Window) {
        let m = &mut self.motion;
        let now = Instant::now();
        let dt = now.duration_since(m.frame).as_secs_f32().min(0.032);
        m.frame = now;
        let mut running = ease(m.page, 0.22) < 1. || ease(m.track, 0.62) < 1.;
        if let Some(i) = m.hover {
            m.cards.entry(i).or_default();
        }
        m.cards.retain(|i, level| {
            let target = if m.hover == Some(*i) { 1. } else { 0. };
            *level += (target - *level) * (1. - (-dt * 21.).exp());
            if (*level - target).abs() < 0.008 {
                *level = target
            } else {
                running = true
            }
            *level > 0. || target > 0.
        });
        if let Some(target) = m.slide {
            let current = f32::from(self.cards.offset().x);
            let goal = target.clamp(-f32::from(self.cards.max_offset().x).abs(), 0.);
            let diff = goal - current;
            if diff.abs() < 0.6 {
                m.slide = None;
                self.cards.set_offset(point(px(goal), px(0.)))
            } else {
                self.cards
                    .set_offset(point(px(current + diff * (1. - (-dt * 16.).exp())), px(0.)));
                running = true
            }
        }
        let show = !self.mini
            && self.p.song.as_ref().is_some_and(|s| {
                self.page == Page::Stage
                    || self.page == Page::Details
                        && self.rows.get(self.selected).is_some_and(|v| v.id == s.id)
            });
        if show && !self.timeline.rows.is_empty() {
            let ms = self.p.ms();
            let index = self.timeline.active(ms);
            if index != m.active {
                m.previous = m.active;
                m.active = index;
                m.line_change = now;
            }
            if ms.abs_diff(m.last_ms) > 1500 {
                m.follow()
            }
            m.last_ms = ms;
            running |= ease(m.line_change, 0.34) < 1.;
            if now >= m.manual_until {
                let view = self.words.bounds();
                if let Some(item) = self.words.bounds_for_item(index.unwrap_or(0)) {
                    let desired = f32::from(
                        view.top() - item.top() + view.size.height * 0.42 - item.size.height * 0.5,
                    );
                    let goal = desired.clamp(-f32::from(self.words.max_offset().y).abs(), 0.);
                    let current = f32::from(self.words.offset().y);
                    let diff = goal - current;
                    if diff.abs() > 0.45 {
                        running = true;
                        self.words.set_offset(point(
                            px(0.),
                            px(current + diff * (1. - (-dt * 11.).exp())),
                        ));
                    }
                } else if ease(m.page, 0.35) < 1. {
                    running = true
                }
            }
        }
        if running {
            w.request_animation_frame()
        }
    }
}

impl Music {
    fn online_view(&self, cx: &mut Cx) -> AnyElement {
        let state = &self.online;
        let mut tabs = row()
            .id("browse-tabs")
            .overflow_x_scroll()
            .flex_shrink_0()
            .gap_2();
        for (name, pl) in [("Треки", false), ("Плейлисты", true)] {
            tabs = tabs.child(
                btn(cx, name, move |v| {
                    v.search(pl);
                    Ok(())
                })
                .when(state.playlists == pl, |d| {
                    d.bg(self.accent())
                        .hover(|h| h.bg(self.accent()))
                        .text_color(rgb(if self.light { 0xffffff } else { 0x23151b }))
                }),
            );
        }
        tabs = tabs
            .child(btn(cx, "Найти", |v| {
                v.search(v.online.playlists);
                Ok(())
            }))
            .child(space())
            .child(btn(cx, "Для меня", |v| {
                let mut keys = vec![];
                for key in v
                    .history
                    .iter()
                    .map(|x| &x.0)
                    .chain(v.rows.iter().filter(|s| s.liked).map(|s| &s.id))
                {
                    if key.parse::<u64>().is_ok() && !keys.contains(key) {
                        keys.push(key.clone());
                        if keys.len() == 4 {
                            break;
                        }
                    }
                }
                if keys.is_empty() {
                    v.msg = "Сначала добавьте треки в избранное".into()
                } else {
                    v.browse(Feed::Mix(keys), true)
                }
                Ok(())
            }))
            .child(btn(cx, "Чарт России", |v| {
                v.browse(Feed::Chart("russia"), true);
                Ok(())
            }))
            .child(btn(cx, "Мировой чарт", |v| {
                v.browse(Feed::Chart("world"), true);
                Ok(())
            }));
        let mut heading = row().gap_3().flex_shrink_0();
        if !state.back.is_empty() {
            heading = heading.child(btn(cx, "Назад", |v| {
                if let Some(feed) = v.online.back.pop() {
                    v.browse(feed, false)
                }
                Ok(())
            }))
        }
        heading = heading.child(
            title(
                state.feed.as_ref().map(Feed::title).unwrap_or_default(),
                25.,
            )
            .truncate()
            .flex_1()
            .min_w_0(),
        );
        if let Some(Feed::Search(q, pl, page)) = &state.feed {
            let (page, pl, q) = (*page, *pl, q.clone());
            if page > 0 {
                let query = q.clone();
                heading = heading.child(btn(cx, "Раньше", move |v| {
                    v.browse(Feed::Search(query.clone(), pl, page - 1), false);
                    Ok(())
                }))
            }
            heading = heading.child(hint(format!("Стр. {}", page + 1)));
            if state.results.more {
                heading = heading.child(btn(cx, "Дальше", move |v| {
                    v.browse(Feed::Search(q.clone(), pl, page + 1), false);
                    Ok(())
                }))
            }
        }
        let mut d = col().size_full().p_5().gap_3().child(tabs).child(heading);
        if state.loading {
            d = d.child(hint("Загружаем…"))
        } else if !state.error.is_empty() {
            d = d.child(row().gap_3().child(hint(state.error.clone())).child(btn(
                cx,
                "Повторить",
                |v| {
                    if let Some(feed) = v.online.feed.clone() {
                        v.browse(feed, false)
                    }
                    Ok(())
                },
            )))
        } else if state.results.items.is_empty() {
            d = d.child(hint("Ничего не найдено. Попробуйте другой запрос."))
        } else {
            d = d.child(
                uniform_list(
                    "remote",
                    state.results.items.len(),
                    cx.processor(|v, range: std::ops::Range<usize>, _, cx| {
                        v.online.show(range.clone());
                        range
                            .filter_map(|ix| {
                                v.online
                                    .results
                                    .items
                                    .get(ix)
                                    .map(|item| v.remote_row(ix, item, cx))
                            })
                            .collect()
                    }),
                )
                .track_scroll(&self.scroll)
                .flex_1(),
            )
        }
        d.into_any_element()
    }
    fn remote_row(&self, ix: usize, item: &discovery::Item, cx: &mut Cx) -> Stateful<Div> {
        let s = &item.song;
        let local = self.rows.iter().find(|r| r.id == s.id);
        let saved = local.is_some_and(Song::saved);
        let liked = local.is_some_and(|r| r.liked);
        let key = s.id.clone();
        let link = item.link.clone();
        let playlist = item.playlist.clone();
        let mut r = click(cx, ("hit", ix), move |v, _, _| {
            if let Some(f) = &playlist {
                v.browse(f.clone(), true)
            } else if let Some(i) = v.rows.iter().position(|t| t.id == key && t.saved()) {
                v.play(i)?
            } else {
                open::that_detached(&link)?
            }
            Ok(())
        })
        .w_full()
        .h(px(60.))
        .gap_3()
        .px_3()
        .child(hint((ix + 1).to_string()).w(px(26.)))
        .child(art(s, 44.))
        .child(
            col()
                .min_w_0()
                .flex_1()
                .child(title(s.title.clone(), 15.).truncate())
                .child(hint(s.artist.clone())),
        )
        .child(hint(if item.playlist.is_some() {
            "Открыть  ›"
        } else if saved {
            "▶  Слушать"
        } else {
            "В Яндексе  ↗"
        }));
        if item.playlist.is_none() {
            let similar = Feed::Similar(s.id.clone(), s.title.clone());
            let raw = item.raw.clone();
            r = r
                .child(
                    click(cx, ("similar", ix), move |v, _, _| {
                        v.browse(similar.clone(), true);
                        Ok(())
                    })
                    .h(px(32.))
                    .px_2()
                    .text_size(px(13.))
                    .child("Похожие"),
                )
                .child(hint(clock(s.ms)).w(px(42.)))
                .child(
                    click(cx, ("like", ix), move |v, _, _| {
                        if !v.store.0.join(AUTH).is_file() {
                            v.go(Page::Account);
                            v.msg = "Войдите в Яндекс, чтобы менять избранное".into()
                        } else if v.job.is_some() {
                            v.msg = "Дождитесь завершения текущей операции".into()
                        } else {
                            v.begin(Task::Favorite(raw.clone(), !liked))
                        }
                        Ok(())
                    })
                    .size(px(38.))
                    .justify_center()
                    .text_size(px(23.))
                    .when(liked, |d| d.text_color(self.accent()))
                    .child(if liked { "♥" } else { "♡" }),
                )
        }
        r
    }
}
