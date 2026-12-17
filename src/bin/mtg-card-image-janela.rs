//! Janela (eframe/egui): cola uma lista e gera uma imagem por carta.
#![forbid(unsafe_code)]
// No Windows, sem isto abre um console preto junto com a janela.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use eframe::egui::{
    self, Align, Color32, ColorImage, FontData, FontDefinitions, FontFamily, FontId, Layout,
    RichText, Stroke, TextureHandle,
};
use mtg_card_image::gerar::{self, ErroGerar, Evento, Resultado, Resumo};
use mtg_card_image::lista;
use mtg_card_image::painel::{
    montar_lista, nomes_padrao, pasta_destino, pode_gerar, resumo_lista, validar_nomes,
    TOPICOS_FIXOS,
};
use mtg_card_image::scryfall::{cache_padrao, Cliente, Config, TransporteUreq};

const BG: Color32 = Color32::from_rgb(0x13, 0x13, 0x16);
const PANEL: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x21);
const FIELD: Color32 = Color32::from_rgb(0x25, 0x25, 0x2c);
const LINE: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x44);
const HOVER: Color32 = Color32::from_rgb(0x30, 0x30, 0x3a);
const FG: Color32 = Color32::from_rgb(0xec, 0xec, 0xec);
const MUTED: Color32 = Color32::from_rgb(0xa0, 0xa0, 0xad);
const GOLD: Color32 = Color32::from_rgb(0xe6, 0xb4, 0x3c);
const GOLD_HI: Color32 = Color32::from_rgb(0xf2, 0xc5, 0x5a);
const INK: Color32 = Color32::from_rgb(0x17, 0x17, 0x1a);
const RED: Color32 = Color32::from_rgb(0xef, 0x6f, 0x6f);
const GREEN: Color32 = Color32::from_rgb(0x6c, 0xc4, 0x8a);

const MINIATURA_W: u32 = 360;
const EXEMPLO: &str = "uma carta por linha\n4 Lightning Bolt\nFire // Ice";

fn negrito() -> FontFamily {
    FontFamily::Name("negrito".into())
}

enum Msg {
    Evento(Evento, Option<Miniatura>),
    Fim(Result<Resumo, String>),
    Pasta(Result<Option<PathBuf>, String>),
}

struct Miniatura {
    largura: usize,
    altura: usize,
    rgba: Vec<u8>,
}

struct Gerada {
    nome: String,
    caminho: PathBuf,
    textura: Option<TextureHandle>,
}

#[derive(Default)]
struct Progresso {
    atual: usize,
    total: usize,
    nome: String,
}

enum Estado {
    Vazio,
    Gerando(Progresso),
    Pronto(Resumo),
}

struct App {
    nome: String,
    /// Um campo por tópico de `TOPICOS_FIXOS`.
    campos: [String; 4],
    /// Nome editável de cada campo (começa em `TOPICOS_FIXOS`).
    nomes: [String; 4],
    base: Option<PathBuf>,
    escolhendo_pasta: bool,
    substituir: bool,
    estado: Estado,
    geradas: Vec<Gerada>,
    avisos: Vec<(String, bool)>,
    erro: Option<String>,
    ja_existe: Option<(PathBuf, String)>,
    aviso_pasta: Option<String>,
    cancelar: Arc<AtomicBool>,
    destino: PathBuf,
    thread: Option<std::thread::JoinHandle<()>>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

fn abrir(caminho: &Path) -> Result<(), String> {
    let programa = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut filho = Command::new(programa)
        .arg(caminho)
        .spawn()
        .map_err(|e| format!("não consegui abrir {} ({programa}: {e})", caminho.display()))?;
    std::thread::spawn(move || {
        let _ = filho.wait();
    });
    Ok(())
}

#[cfg(windows)]
fn escolher_pasta(inicio: &Path) -> Result<Option<PathBuf>, String> {
    Ok(rfd::FileDialog::new().set_directory(inicio).pick_folder())
}

#[cfg(not(windows))]
fn escolher_pasta(inicio: &Path) -> Result<Option<PathBuf>, String> {
    let tentativas: [(&str, Vec<std::ffi::OsString>); 2] = [
        (
            "kdialog",
            vec!["--getexistingdirectory".into(), inicio.into()],
        ),
        (
            "zenity",
            vec!["--file-selection".into(), "--directory".into()],
        ),
    ];
    for (prog, args) in tentativas {
        match Command::new(prog).args(&args).output() {
            Ok(saida) => {
                if !saida.status.success() {
                    if saida.status.code() == Some(1) {
                        return Ok(None);
                    }
                    continue;
                }
                let texto = String::from_utf8_lossy(&saida.stdout);
                let linha = texto.trim_end_matches(['\n', '\r']);
                return Ok(if linha.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(linha))
                });
            }
            Err(_) => continue,
        }
    }
    Err("Não consegui abrir um seletor de pasta (instale ou verifique kdialog/zenity).".to_string())
}

fn miniatura(caminho: &Path) -> Option<Miniatura> {
    let img = image::open(caminho).ok()?;
    let altura = (u64::from(img.height()) * u64::from(MINIATURA_W) / u64::from(img.width().max(1)))
        .max(1) as u32;
    let rgba = img
        .resize_exact(MINIATURA_W, altura, image::imageops::FilterType::Triangle)
        .to_rgba8();
    Some(Miniatura {
        largura: rgba.width() as usize,
        altura: rgba.height() as usize,
        rgba: rgba.into_raw(),
    })
}

impl App {
    fn novo() -> Self {
        let (tx, rx) = channel();
        let (base, aviso_pasta) = match gerar::dir_downloads() {
            Ok(b) => (Some(b), None),
            Err(e) => (
                None,
                Some(format!("{e}; escolha uma pasta em \"Alterar pasta…\"")),
            ),
        };
        App {
            nome: String::new(),
            campos: Default::default(),
            nomes: nomes_padrao(),
            base,
            escolhendo_pasta: false,
            substituir: false,
            estado: Estado::Vazio,
            geradas: Vec::new(),
            avisos: Vec::new(),
            erro: None,
            ja_existe: None,
            aviso_pasta,
            cancelar: Arc::new(AtomicBool::new(false)),
            destino: PathBuf::new(),
            thread: None,
            tx,
            rx,
        }
    }

    fn texto(&self) -> String {
        montar_lista(&self.nomes, &self.campos)
    }

    fn erro_nomes(&self) -> Option<String> {
        validar_nomes(&self.nomes, &self.campos)
    }

    fn pode_gerar(&self) -> bool {
        self.erro_nomes().is_none() && pode_gerar(&self.nome, &self.texto(), self.gerando())
    }

    fn gerando(&self) -> bool {
        matches!(self.estado, Estado::Gerando(_))
    }

    fn iniciar(&mut self, ctx: &egui::Context, sobrescrever: bool) {
        self.erro = None;
        self.ja_existe = None;
        if !self.pode_gerar() {
            return;
        }
        let Some(base) = self.base.clone() else {
            return;
        };
        let destino = match pasta_destino(&base, &self.nome) {
            Ok(d) => d,
            Err(e) => {
                self.erro = Some(e);
                return;
            }
        };
        let lista = match lista::parse(&self.texto()) {
            Ok(l) => l,
            Err(e) => {
                self.erro = Some(e.to_string());
                return;
            }
        };
        let alvos = match gerar::planejar(&lista, &destino, sobrescrever || self.substituir) {
            Ok(a) => a,
            Err(ErroGerar::JaExiste(_)) => {
                self.ja_existe = Some((destino.clone(), self.texto()));
                return;
            }
            Err(e) => {
                self.erro = Some(e.to_string());
                return;
            }
        };
        self.geradas.clear();
        self.avisos.clear();
        self.estado = Estado::Gerando(Progresso {
            total: lista.cartas.len(),
            ..Progresso::default()
        });
        let cancelar = Arc::new(AtomicBool::new(false));
        self.cancelar = cancelar.clone();
        self.destino = destino.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.thread = Some(std::thread::spawn(move || {
            let cliente = Cliente::novo(
                TransporteUreq::novo(),
                Config {
                    cache: cache_padrao(),
                    ..Config::default()
                },
            )
            .com_cancelar(cancelar.clone());
            let res = gerar::gerar(&cliente, &lista, &alvos, &destino, &cancelar, |ev| {
                let mini = match &ev {
                    Evento::Carta {
                        resultado: Resultado::Gerada { caminho, .. },
                        ..
                    } => miniatura(caminho),
                    _ => None,
                };
                let _ = tx.send(Msg::Evento(ev, mini));
                ctx.request_repaint();
            });
            let _ = tx.send(Msg::Fim(res.map_err(|e| e.to_string())));
            ctx.request_repaint();
        }));
    }

    fn receber(&mut self, ctx: &egui::Context) {
        let terminou = self.thread.as_ref().is_some_and(|t| t.is_finished());
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Evento(Evento::Inicio { total }, _) => {
                    if let Estado::Gerando(p) = &mut self.estado {
                        p.total = total;
                    }
                }
                Msg::Evento(
                    Evento::Carta {
                        indice,
                        nome,
                        resultado,
                    },
                    mini,
                ) => {
                    if let Estado::Gerando(p) = &mut self.estado {
                        p.atual = indice + 1;
                        p.nome = nome.clone();
                    }
                    match resultado {
                        Resultado::NaoEncontrada { linha } => {
                            self.avisos
                                .push((format!("{nome}: não encontrada (linha {linha})"), true));
                        }
                        Resultado::Gerada {
                            caminho,
                            notas,
                            avisos,
                        } => {
                            for t in notas.iter().chain(avisos.iter()) {
                                self.avisos.push((format!("{nome}: {t}"), false));
                            }
                            let textura = mini.map(|m| {
                                let img = ColorImage::from_rgba_unmultiplied(
                                    [m.largura, m.altura],
                                    &m.rgba,
                                );
                                ctx.load_texture(
                                    caminho.display().to_string(),
                                    img,
                                    egui::TextureOptions::LINEAR,
                                )
                            });
                            self.geradas.push(Gerada {
                                nome,
                                caminho,
                                textura,
                            });
                        }
                    }
                }
                Msg::Fim(Ok(resumo)) => self.estado = Estado::Pronto(resumo),
                Msg::Fim(Err(e)) => self.finalizar_com_erro(e),
                Msg::Pasta(res) => {
                    self.escolhendo_pasta = false;
                    match res {
                        Ok(Some(p)) => {
                            self.base = Some(p);
                            self.aviso_pasta = None;
                        }
                        Ok(None) => {}
                        Err(e) => self.aviso_pasta = Some(e),
                    }
                }
            }
        }
        if terminou && self.gerando() {
            self.thread = None;
            self.finalizar_com_erro("a geração parou inesperadamente".to_string());
        } else if terminou {
            self.thread = None;
        }
        if self.gerando() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn finalizar_com_erro(&mut self, e: String) {
        self.erro = Some(e);
        self.estado = if self.geradas.is_empty() {
            Estado::Vazio
        } else {
            Estado::Pronto(Resumo {
                geradas: self.geradas.len(),
                faltaram: false,
                cancelado: false,
                dir: self.destino.clone(),
            })
        };
    }

    fn alterar_pasta(&mut self, ctx: &egui::Context) {
        self.escolhendo_pasta = true;
        let tx = self.tx.clone();
        let inicio = self.base.clone().unwrap_or_else(|| PathBuf::from("."));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Pasta(escolher_pasta(&inicio)));
            ctx.request_repaint();
        });
    }

    fn cabecalho(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("MTG Card Image")
                    .font(FontId::new(20.0, negrito()))
                    .color(FG),
            );
            ui.label(RichText::new("Lista → uma imagem por carta").color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("Imagens e dados via Scryfall")
                        .size(12.0)
                        .color(MUTED),
                );
            });
        });
    }

    fn painel_lista(&mut self, ui: &mut egui::Ui, altura: f32) {
        let mut resumo = resumo_lista(&self.texto());
        resumo.erro = self.erro_nomes().or(resumo.erro);
        painel(ui, |ui| {
            ui.horizontal(|ui| {
                titulo(ui, "Lista");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if link(ui, "Limpar tudo").clicked() {
                        self.campos.iter_mut().for_each(String::clear);
                        self.nomes = nomes_padrao();
                    }
                });
            });
            ui.horizontal(|ui| {
                if let Some(e) = &resumo.erro {
                    ui.add(egui::Label::new(RichText::new(e).color(RED).size(12.5)).wrap());
                } else if resumo.cartas > 0 {
                    chip(
                        ui,
                        &format!(
                            "{} {} · {} {}",
                            resumo.topicos,
                            if resumo.topicos == 1 {
                                "tópico"
                            } else {
                                "tópicos"
                            },
                            resumo.cartas,
                            if resumo.cartas == 1 {
                                "carta"
                            } else {
                                "cartas"
                            }
                        ),
                        GREEN,
                    );
                } else {
                    chip(ui, "0 tópicos · 0 cartas", MUTED);
                }
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("lista")
                .max_height(altura)
                .show(ui, |ui| {
                    // 4 campos dividem a altura; cabeçalho + espaço ≈ 56 px cada.
                    let h_campo = ((altura - 4.0 * 56.0) / 4.0).max(72.0);
                    for i in 0..4 {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.nomes[i])
                                    .id_salt(("nome", i))
                                    .font(FontId::new(13.5, negrito()))
                                    .text_color(FG)
                                    .hint_text(RichText::new(TOPICOS_FIXOS[i]).color(MUTED))
                                    .desired_width(220.0),
                            );
                            ui.label(
                                RichText::new(":")
                                    .font(FontId::new(13.5, negrito()))
                                    .color(FG),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if link(ui, "Limpar").clicked() {
                                    self.campos[i].clear();
                                }
                                if link(ui, "Colar").clicked() {
                                    if let Ok(mut c) = arboard::Clipboard::new() {
                                        if let Ok(t) = c.get_text() {
                                            self.campos[i] = t;
                                        }
                                    }
                                }
                            });
                        });
                        ui.add_sized(
                            [ui.available_width(), h_campo],
                            egui::TextEdit::multiline(&mut self.campos[i])
                                .id_salt(("campo", i))
                                .font(FontId::monospace(14.0))
                                .hint_text(
                                    RichText::new(if i == 0 { EXEMPLO } else { "" })
                                        .color(MUTED)
                                        .monospace(),
                                )
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.0);
                    }
                });
        });
    }

    fn painel_resultado(&mut self, ui: &mut egui::Ui) {
        painel(ui, |ui| {
            titulo(ui, "Resultado");
            ui.add_space(6.0);
            let mut cancelar = false;
            match &self.estado {
                Estado::Vazio if self.geradas.is_empty() => {
                    ui.label(RichText::new("Ainda sem imagens").font(FontId::new(15.0, negrito())));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Cole a lista, dê um nome e clique em Gerar imagens (atalho: Ctrl+Enter).\n\n\
                             Ao terminar, aqui aparecem as miniaturas, os avisos e o botão para abrir a pasta.",
                        )
                        .color(MUTED),
                    );
                }
                Estado::Gerando(p) => {
                    let texto = if p.atual == 0 {
                        "Preparando…".to_string()
                    } else {
                        format!("Carta {} de {}: {}", p.atual, p.total, p.nome)
                    };
                    ui.label(texto);
                    let fracao = if p.total == 0 {
                        0.0
                    } else {
                        p.atual as f32 / p.total as f32
                    };
                    ui.add(egui::ProgressBar::new(fracao).fill(GOLD));
                    if ui.button("Cancelar").clicked() {
                        cancelar = true;
                    }
                }
                _ => {}
            }
            if cancelar {
                self.cancelar.store(true, Ordering::SeqCst);
            }
            if let Estado::Pronto(r) = &self.estado {
                let mut t = format!(
                    "{} {} em {}",
                    r.geradas,
                    if r.geradas == 1 { "imagem" } else { "imagens" },
                    r.dir.display()
                );
                if r.cancelado {
                    t.push_str(" (cancelado)");
                }
                ui.label(RichText::new(t).color(GREEN));
                if link(ui, "Abrir pasta").clicked() {
                    if let Err(e) = abrir(&r.dir) {
                        self.aviso_pasta = Some(e);
                    }
                }
            }
            if !self.geradas.is_empty() || !self.avisos.is_empty() {
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("resultado")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let esp = ui.spacing().item_spacing.x;
                        let largura = ((ui.available_width() - esp) / 2.0).floor().max(40.0);
                        ui.horizontal_wrapped(|ui| {
                            for g in &self.geradas {
                                if let Some(t) = &g.textura {
                                    let escala = largura / t.size_vec2().x;
                                    let r = ui
                                        .add(
                                            egui::Image::new(t)
                                                .fit_to_exact_size(t.size_vec2() * escala)
                                                .sense(egui::Sense::click()),
                                        )
                                        .on_hover_text(&g.nome)
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if r.clicked() {
                                        if let Err(e) = abrir(&g.caminho) {
                                            self.aviso_pasta = Some(e);
                                        }
                                    }
                                } else if ui.link(&g.nome).clicked() {
                                    if let Err(e) = abrir(&g.caminho) {
                                        self.aviso_pasta = Some(e);
                                    }
                                }
                            }
                        });
                        ui.add_space(6.0);
                        for (t, erro) in &self.avisos {
                            ui.add(
                                egui::Label::new(RichText::new(t).size(12.5).color(if *erro {
                                    RED
                                } else {
                                    MUTED
                                }))
                                .wrap(),
                            );
                        }
                    });
            }
        });
    }

    fn rodape(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Salvar em").size(12.0).color(MUTED));
                let caminho = self
                    .base
                    .as_ref()
                    .map_or("(escolha uma pasta)".to_string(), |b| {
                        b.display().to_string()
                    });
                ui.label(RichText::new(caminho).monospace());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ok = self.base.is_some() && self.pode_gerar();
                let botao = egui::Button::new(
                    RichText::new("Gerar imagens")
                        .font(FontId::new(16.0, negrito()))
                        .color(INK),
                )
                .fill(GOLD)
                .min_size(egui::vec2(190.0, 44.0));
                if ui.add_enabled(ok, botao).clicked() {
                    self.iniciar(&ctx, false);
                }
                ui.label(RichText::new("Ctrl+Enter").size(12.0).color(MUTED));
                ui.checkbox(&mut self.substituir, "Substituir imagens existentes");
                if ui
                    .add_enabled(
                        !self.gerando() && !self.escolhendo_pasta,
                        egui::Button::new("Alterar pasta…"),
                    )
                    .clicked()
                {
                    self.alterar_pasta(&ctx);
                }
            });
        });
    }
}

fn painel(ui: &mut egui::Ui, conteudo: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(4.0)
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            conteudo(ui);
        });
}

fn titulo(ui: &mut egui::Ui, t: &str) {
    ui.label(
        RichText::new(t)
            .font(FontId::new(15.0, negrito()))
            .color(FG),
    );
}

fn link(ui: &mut egui::Ui, t: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(t).size(12.5).color(GOLD)).frame(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn chip(ui: &mut egui::Ui, t: &str, cor: Color32) {
    egui::Frame::new()
        .fill(BG)
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(t).size(12.5).color(cor));
        });
}

fn estilo(ctx: &egui::Context) {
    let mut fontes = FontDefinitions::default();
    fontes.font_data.insert(
        "inter".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fontes.font_data.insert(
        "inter-negrito".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    fontes
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".into());
    let mut fam_negrito = vec!["inter-negrito".to_string()];
    if let Some(p) = fontes.families.get(&FontFamily::Proportional) {
        fam_negrito.extend(p.iter().cloned());
    }
    fontes.families.insert(negrito(), fam_negrito);
    ctx.set_fonts(fontes);

    // Sempre escuro: no Windows o egui seguiria o tema claro do sistema.
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(FG);
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = FIELD;
        v.faint_bg_color = PANEL;
        v.selection.bg_fill = GOLD;
        v.selection.stroke = Stroke::new(1.0_f32, INK);
        v.hyperlink_color = GOLD;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.inactive.bg_fill = FIELD;
        v.widgets.inactive.weak_bg_fill = FIELD;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.hovered.bg_fill = HOVER;
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, GOLD);
        v.widgets.active.bg_fill = GOLD_HI;
        v.widgets.active.weak_bg_fill = HOVER;
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 7.0);
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receber(ctx);
        let atalho = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        if atalho {
            self.iniciar(ctx, false);
        }

        egui::TopBottomPanel::top("cab")
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| self.cabecalho(ui));

        egui::TopBottomPanel::bottom("rodape")
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| self.rodape(ui));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show(ctx, |ui| {
                ui.columns(2, |cols| {
                    let esq = &mut cols[0];
                    esq.label(RichText::new("Nome da lista").size(13.0));
                    esq.add(
                        egui::TextEdit::singleline(&mut self.nome)
                            .hint_text(
                                RichText::new("obrigatório; vira o nome da pasta").color(MUTED),
                            )
                            .desired_width(f32::INFINITY)
                            .margin(egui::vec2(10.0, 8.0)),
                    );
                    let destino_atual = self.base.as_ref().map(|b| pasta_destino(b, &self.nome));
                    let destino = match &destino_atual {
                        Some(Ok(p)) => p.display().to_string(),
                        Some(Err(e)) => e.clone(),
                        None => "escolha uma pasta".to_string(),
                    };
                    esq.label(
                        RichText::new(format!("Pasta: {destino}"))
                            .size(12.0)
                            .color(MUTED),
                    );
                    let aviso_valido = match (&self.ja_existe, &destino_atual) {
                        (Some((d, t)), Some(Ok(atual))) => d == atual && *t == self.texto(),
                        _ => false,
                    };
                    if aviso_valido {
                        let mut refazer = false;
                        esq.horizontal(|ui| {
                            ui.label(RichText::new("Já existem imagens nessa pasta").color(RED));
                            if link(ui, "Substituir").clicked() {
                                refazer = true;
                            }
                        });
                        if refazer {
                            self.iniciar(ctx, true);
                        }
                    }
                    if let Some(e) = &self.erro {
                        esq.add(egui::Label::new(RichText::new(e).color(RED)).wrap());
                    }
                    if let Some(a) = &self.aviso_pasta {
                        esq.label(RichText::new(a).color(RED));
                    }
                    let h = esq.available_height() - 40.0;
                    self.painel_lista(esq, h.max(160.0));

                    self.painel_resultado(&mut cols[1]);
                });
            });
    }
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("MTG Card Image")
        .with_app_id("mtg-card-image")
        .with_inner_size([1200.0, 820.0])
        .with_min_inner_size([900.0, 640.0]);
    if let Some((rgba, width, height)) = mtg_card_image::icone::decodificar() {
        viewport = viewport.with_icon(std::sync::Arc::new(egui::IconData {
            rgba,
            width,
            height,
        }));
    }
    let opcoes = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "MTG Card Image",
        opcoes,
        Box::new(|cc| {
            estilo(&cc.egui_ctx);
            Ok(Box::new(App::novo()))
        }),
    )
}
