//! Isolated demonstration data. Passwords and tokens are random and written to a local
//! file (never committed). Safe to run once on an empty database.
use epiccms_application::actor::Actor;
use epiccms_application::{App, assets, auth, contents, schemas, security, spaces};
use epiccms_domain::richtext::parse_markup;
use epiccms_shared_contracts::*;
use serde_json::{Value, json};
use std::path::Path;
use uuid::Uuid;

fn schema(v: Value) -> ComponentSchema {
    serde_json::from_value(v).expect("valid demo schema")
}

pub fn demo_components() -> Vec<ComponentSchema> {
    vec![
        schema(
            json!({"key":"hero","kind":"nested","name":"Hero","previewField":"title","fields":[
            {"key":"eyebrow","type":"text","label":"Sur-titre","maxLength":60},
            {"key":"title","type":"text","label":"Titre","required":true,"maxLength":120},
            {"key":"description","type":"richtext","label":"Description"},
            {"key":"image","type":"asset","label":"Image","accept":["image/*"]},
            {"key":"cta","type":"link","label":"Appel à l'action"},
            {"key":"variant","type":"select","label":"Variante","options":["light","dark"],"default":"dark"}]}),
        ),
        schema(
            json!({"key":"text","kind":"nested","name":"Texte","previewField":"heading","fields":[
            {"key":"heading","type":"text","label":"Intertitre","maxLength":120},
            {"key":"body","type":"richtext","label":"Contenu","required":true}]}),
        ),
        schema(
            json!({"key":"card","kind":"nested","name":"Carte","previewField":"title","fields":[
            {"key":"title","type":"text","label":"Titre","required":true,"maxLength":80},
            {"key":"body","type":"textarea","label":"Texte","maxLength":400},
            {"key":"image","type":"asset","label":"Image","accept":["image/*"]},
            {"key":"link","type":"link","label":"Lien"}]}),
        ),
        schema(
            json!({"key":"cards","kind":"nested","name":"Grille de cartes","previewField":"heading","fields":[
            {"key":"heading","type":"text","label":"Titre de section","maxLength":120},
            {"key":"columns","type":"select","label":"Colonnes","options":["2","3"],"default":"3"},
            {"key":"items","type":"blocks","label":"Cartes","allow":["card"],"maxItems":6}]}),
        ),
        schema(
            json!({"key":"faq_item","kind":"nested","name":"Question","previewField":"question","fields":[
            {"key":"question","type":"text","label":"Question","required":true,"maxLength":200},
            {"key":"answer","type":"richtext","label":"Réponse","required":true}]}),
        ),
        schema(
            json!({"key":"faq","kind":"nested","name":"FAQ","previewField":"heading","fields":[
            {"key":"heading","type":"text","label":"Titre","maxLength":120},
            {"key":"items","type":"blocks","label":"Questions","allow":["faq_item"]}]}),
        ),
        schema(
            json!({"key":"media","kind":"nested","name":"Média","previewField":"caption","fields":[
            {"key":"image","type":"asset","label":"Image","required":true,"accept":["image/*"]},
            {"key":"caption","type":"text","label":"Légende","maxLength":200},
            {"key":"layout","type":"select","label":"Disposition","options":["wide","contained"],"default":"contained"}]}),
        ),
        schema(
            json!({"key":"page","kind":"root","name":"Page","previewField":"title","fields":[
            {"key":"title","type":"text","label":"Titre","required":true,"maxLength":120},
            {"key":"body","type":"blocks","label":"Sections","allow":["hero","text","cards","faq","media"]},
            {"key":"related","type":"relations","label":"Pages liées","to":["page"],"maxItems":3}]}),
        ),
        schema(
            json!({"key":"article","kind":"root","name":"Article","previewField":"title","fields":[
            {"key":"title","type":"text","label":"Titre","required":true,"maxLength":160},
            {"key":"excerpt","type":"textarea","label":"Chapô","maxLength":300},
            {"key":"date","type":"date","label":"Date"},
            {"key":"author","type":"text","label":"Auteur"},
            {"key":"body","type":"richtext","label":"Contenu"}]}),
        ),
        schema(
            json!({"key":"footer","kind":"global","name":"Pied de page","fields":[
            {"key":"tagline","type":"text","label":"Signature","maxLength":160},
            {"key":"contact_email","type":"text","label":"E-mail de contact"},
            {"key":"note","type":"richtext","label":"Mentions"}]}),
        ),
    ]
}

fn block(component: &str, fields: Value) -> Value {
    json!({"id": Uuid::now_v7(), "component": component, "schemaVersion": 1, "fields": fields})
}

fn rt(src: &str) -> Value {
    parse_markup(src)
}

#[allow(clippy::too_many_arguments)]
async fn create_page(
    app: &App,
    actor: &Actor,
    access: &epiccms_application::SpaceAccess,
    name: &str,
    path: &str,
    locale: &str,
    body: Vec<Value>,
    publish: bool,
) -> anyhow::Result<ContentDto> {
    let c = contents::create(
        app,
        actor,
        access,
        CreateContentRequest {
            content_type: "page".into(),
            name: name.into(),
            locale: Some(locale.into()),
            path: Some(path.into()),
            ..Default::default()
        },
    )
    .await
    .map_err(crate::app_error)?;
    let mut doc = c.document.clone();
    doc.fields.insert("body".into(), Value::Array(body));
    doc.seo = Some(Seo {
        title: Some(format!("{name} — Atelier Lumen")),
        description: Some(format!(
            "{name} : agencement, mobilier et restauration sur mesure."
        )),
        ..Default::default()
    });
    let saved = contents::save_revision(
        app,
        actor,
        access,
        c.id,
        SaveRevisionRequest {
            locale: Some(locale.into()),
            expected_version: Some(c.version),
            document: Some(doc),
            message: Some("seed".into()),
            ..Default::default()
        },
    )
    .await
    .map_err(crate::app_error)?;
    if publish {
        contents::publish(
            app,
            actor,
            access,
            c.id,
            PublishRequest {
                locale: Some(locale.into()),
                revision: saved.version,
                idempotency_key: None,
            },
        )
        .await
        .map_err(crate::app_error)?;
    }
    contents::get(app, access, c.id, Some(locale))
        .await
        .map_err(crate::app_error)
}

pub async fn seed_demo(app: &App, output: &str) -> anyhow::Result<()> {
    if app
        .resolve_space("atelier")
        .await
        .map_err(crate::app_error)?
        .is_some()
    {
        anyhow::bail!("demo data already present (space `atelier` exists)");
    }
    let system = Actor::system("seed");
    let admin_password = security::random_secret();
    let editor_password = security::random_secret();
    let publisher_password = security::random_secret();
    let admin = auth::bootstrap_admin(
        app,
        "admin@demo.epiccms.test",
        "Camille Admin",
        &admin_password,
    )
    .await
    .map_err(crate::app_error)?;
    let mut admin_actor = system.clone();
    admin_actor.user_id = Some(admin.id);
    admin_actor.id = Some(admin.id);
    admin_actor.kind = epiccms_domain::auth::ActorKind::User;
    admin_actor.label = admin.display_name.clone();
    for (email, name, pw) in [
        ("editor@demo.epiccms.test", "Léo Éditeur", &editor_password),
        (
            "publisher@demo.epiccms.test",
            "Inès Publication",
            &publisher_password,
        ),
    ] {
        auth::create_user(
            app,
            &admin_actor,
            CreateUserRequest {
                email: email.into(),
                display_name: name.into(),
                password: pw.clone(),
                is_instance_admin: false,
            },
        )
        .await
        .map_err(crate::app_error)?;
    }

    let atelier = spaces::create(
        app,
        &admin_actor,
        CreateSpaceRequest {
            organization: "demo".into(),
            name: "Atelier Lumen".into(),
            slug: Some("atelier".into()),
            locales: vec!["fr-FR".into(), "en-GB".into()],
            default_locale: Some("fr-FR".into()),
            preview_url: Some("http://localhost:4000/".into()),
        },
    )
    .await
    .map_err(crate::app_error)?;
    spaces::update(app, &admin_actor, "atelier", UpdateSpaceRequest { agent_publish_policy: Some("approval_required".into()), guidelines: Some("Ton chaleureux et précis. Phrases courtes. Toujours un texte alternatif pour les images.".into()), ..Default::default() })
        .await
        .map_err(crate::app_error)?;
    let studio = spaces::create(
        app,
        &admin_actor,
        CreateSpaceRequest {
            organization: "demo".into(),
            name: "Studio Nord".into(),
            slug: Some("studio".into()),
            locales: vec!["en-GB".into()],
            default_locale: None,
            preview_url: Some("http://localhost:4100/".into()),
        },
    )
    .await
    .map_err(crate::app_error)?;
    // Demo spaces exist to try the assistant: agree to send their content to the model.
    for id in [atelier.id, studio.id] {
        epiccms_persistence::spaces::set_assistant_consent(
            &app.db,
            id,
            Some((time::OffsetDateTime::now_utc(), admin.id)),
        )
        .await?;
    }
    app.spaces_cache.invalidate();
    spaces::upsert_member(
        app,
        &admin_actor,
        "atelier",
        UpsertMemberRequest {
            email: "editor@demo.epiccms.test".into(),
            role: "editor".into(),
        },
    )
    .await
    .map_err(crate::app_error)?;
    spaces::upsert_member(
        app,
        &admin_actor,
        "atelier",
        UpsertMemberRequest {
            email: "publisher@demo.epiccms.test".into(),
            role: "publisher".into(),
        },
    )
    .await
    .map_err(crate::app_error)?;

    for slug in ["atelier", "studio"] {
        let access = app
            .access(&admin_actor, slug)
            .await
            .map_err(crate::app_error)?;
        for s in demo_components() {
            schemas::create(
                app,
                &admin_actor,
                &access,
                CreateComponentRequest {
                    schema: s,
                    organization: Default::default(),
                },
            )
            .await
            .map_err(crate::app_error)?;
        }
        // The whole starter library, filed in folders, with its sections allowed in pages.
        epiccms_application::kits::install(app, &admin_actor, &access, "starter")
            .await
            .map_err(crate::app_error)?;
    }

    // media
    let access = app
        .access(&admin_actor, "atelier")
        .await
        .map_err(crate::app_error)?;
    let mut hero_image: Option<Uuid> = None;
    let fixture = Path::new("tests/fixtures/demo-hero.png");
    if let Ok(bytes) = std::fs::read(fixture) {
        let ticket = assets::prepare(
            app,
            &admin_actor,
            &access,
            PrepareUploadRequest {
                filename: "atelier-hero.png".into(),
                mime: Some("image/png".into()),
                size: Some(bytes.len() as i64),
                folder_id: None,
            },
        )
        .await
        .map_err(crate::app_error)?;
        assets::upload(
            app,
            "atelier",
            ticket.asset.id,
            &ticket.upload_token,
            bytes::Bytes::from(bytes),
        )
        .await
        .map_err(crate::app_error)?;
        let a = assets::complete(app, &admin_actor, &access, ticket.asset.id)
            .await
            .map_err(crate::app_error)?;
        assets::update(
            app,
            &admin_actor,
            &access,
            a.id,
            UpdateAssetRequest {
                alt: Some(
                    [
                        (
                            "fr-FR".to_string(),
                            "Établi de l'atelier baigné de lumière".to_string(),
                        ),
                        ("en-GB".to_string(), "Workbench bathed in light".to_string()),
                    ]
                    .into(),
                ),
                attribution: Some(Some("© Atelier Lumen (démo)".into())),
                ..Default::default()
            },
        )
        .await
        .map_err(crate::app_error)?;
        hero_image = Some(a.id);
    }
    let image = |id: Option<Uuid>| id.map(|i| json!({"assetId": i})).unwrap_or(Value::Null);
    let mut hero_fields = json!({"eyebrow": "Atelier d'ébénisterie", "title": "Des solutions sur mesure", "description": rt("Agencement, mobilier et restauration : **un atelier**, un interlocuteur, des matériaux choisis."), "cta": {"kind": "url", "url": "/services", "label": "Découvrir nos services"}, "variant": "dark"});
    if hero_image.is_some() {
        hero_fields["image"] = image(hero_image);
    }
    let services = create_page(app, &admin_actor, &access, "Nos prestations", "/services", "fr-FR", vec![
        block("hero", json!({"title": "Nos prestations", "description": rt("Trois métiers complémentaires au service de vos projets."), "variant": "light"})),
        block("text", json!({"heading": "Une méthode simple", "body": rt("1. Visite et relevés\n2. Dessin et devis\n3. Fabrication à l'atelier\n4. Pose et finitions")})),
    ], true).await?;
    let home = create_page(app, &admin_actor, &access, "Accueil", "/", "fr-FR", vec![
        block("hero", hero_fields),
        block("cards", json!({"heading": "Nos métiers", "columns": "3", "items": [
            block("card", json!({"title": "Agencement", "body": "Cuisines, bibliothèques et rangements dessinés pour votre lieu.", "link": {"kind": "content", "contentId": services.id, "label": "En savoir plus"}})),
            block("card", json!({"title": "Mobilier", "body": "Tables, assises et pièces uniques en bois massif."})),
            block("card", json!({"title": "Restauration", "body": "Redonner vie aux meubles anciens dans le respect des techniques."})),
        ]})),
        block("text", json!({"heading": "L'atelier", "body": rt("Fondé en 2009, l'atelier travaille **le chêne, le noyer et le frêne** issus de forêts gérées durablement.\n\nChaque projet commence par une visite : nous écoutons, mesurons, puis dessinons.")})),
        block("faq", json!({"heading": "Questions fréquentes", "items": [
            block("faq_item", json!({"question": "Quels sont vos délais ?", "answer": rt("Comptez **6 à 10 semaines** entre la validation du devis et la pose.")})),
            block("faq_item", json!({"question": "Intervenez-vous hors de Lyon ?", "answer": rt("Oui, dans toute la région Auvergne-Rhône-Alpes.")})),
            block("faq_item", json!({"question": "Le devis est-il gratuit ?", "answer": rt("Le premier rendez-vous et le devis sont offerts.")})),
        ]})),
    ], true).await?;
    // English translation of the home page
    let en = contents::create_translation(
        app,
        &admin_actor,
        &access,
        home.id,
        CreateTranslationRequest {
            source_locale: "fr-FR".into(),
            target_locale: "en-GB".into(),
            path: Some("/".into()),
            expected_source_version: None,
        },
    )
    .await
    .map_err(crate::app_error)?;
    let mut en_doc = en.document.clone();
    en_doc.fields.insert("title".into(), json!("Home"));
    if let Some(Value::Array(body)) = en_doc.fields.get_mut("body")
        && let Some(hero) = body.first_mut()
    {
        hero["fields"]["title"] = json!("Bespoke woodwork");
        hero["fields"]["eyebrow"] = json!("Cabinet-making workshop");
        hero["fields"]["description"] =
            rt("Fitted furniture, bespoke pieces and restoration: **one workshop**, one contact.");
        hero["fields"]["cta"] = json!({"kind": "url", "url": "/services", "label": "Our services"});
    }
    let saved = contents::save_revision(
        app,
        &admin_actor,
        &access,
        home.id,
        SaveRevisionRequest {
            locale: Some("en-GB".into()),
            expected_version: Some(en.version),
            document: Some(en_doc),
            message: Some("translation".into()),
            ..Default::default()
        },
    )
    .await
    .map_err(crate::app_error)?;
    contents::publish(
        app,
        &admin_actor,
        &access,
        home.id,
        PublishRequest {
            locale: Some("en-GB".into()),
            revision: saved.version,
            idempotency_key: None,
        },
    )
    .await
    .map_err(crate::app_error)?;
    let footer = contents::create(app, &admin_actor, &access, CreateContentRequest { content_type: "footer".into(), name: "Pied de page".into(), path: Some("/_globals/footer".into()), fields: Some(serde_json::from_value(json!({"tagline": "Atelier Lumen — ébénisterie à Lyon", "contact_email": "bonjour@atelier-lumen.example"})).unwrap_or_default()), ..Default::default() }).await.map_err(crate::app_error)?;
    contents::publish(
        app,
        &admin_actor,
        &access,
        footer.id,
        PublishRequest {
            locale: None,
            revision: footer.version,
            idempotency_key: None,
        },
    )
    .await
    .map_err(crate::app_error)?;

    let studio_access = app
        .access(&admin_actor, "studio")
        .await
        .map_err(crate::app_error)?;
    let st_home = contents::create(
        app,
        &admin_actor,
        &studio_access,
        CreateContentRequest {
            content_type: "page".into(),
            name: "Studio Nord".into(),
            path: Some("/".into()),
            ..Default::default()
        },
    )
    .await
    .map_err(crate::app_error)?;
    let mut doc = st_home.document.clone();
    doc.fields.insert("body".into(), json!([
        block("hero", json!({"title": "Studio Nord", "description": rt("Architecture d'intérieur — a second, independent client."), "variant": "light"})),
        block("text", json!({"heading": "About", "body": rt("This page is rendered **server-side** by a Node.js site without any framework.")})),
    ]));
    let saved = contents::save_revision(
        app,
        &admin_actor,
        &studio_access,
        st_home.id,
        SaveRevisionRequest {
            expected_version: Some(st_home.version),
            document: Some(doc),
            ..Default::default()
        },
    )
    .await
    .map_err(crate::app_error)?;
    contents::publish(
        app,
        &admin_actor,
        &studio_access,
        st_home.id,
        PublishRequest {
            locale: None,
            revision: saved.version,
            idempotency_key: None,
        },
    )
    .await
    .map_err(crate::app_error)?;

    let atelier_delivery = spaces::create_token(
        app,
        &admin_actor,
        "atelier",
        CreateTokenRequest {
            oauth: None,
            kind: "delivery".into(),
            name: "Site démo".into(),
            scopes: vec![],
            expires_in_days: None,
        },
    )
    .await
    .map_err(crate::app_error)?;
    let studio_delivery = spaces::create_token(
        app,
        &admin_actor,
        "studio",
        CreateTokenRequest {
            oauth: None,
            kind: "delivery".into(),
            name: "Site SSR".into(),
            scopes: vec![],
            expires_in_days: None,
        },
    )
    .await
    .map_err(crate::app_error)?;
    let mcp = spaces::create_token(
        app,
        &admin_actor,
        "atelier",
        CreateTokenRequest {
            oauth: None,
            kind: "mcp".into(),
            name: "Agent rédactionnel".into(),
            scopes: [
                "spaces:read",
                "schemas:read",
                "schemas:write",
                "content:read",
                "content:write",
                "assets:read",
                "assets:write",
                "preview:read",
                "export:read",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            expires_in_days: Some(30),
        },
    )
    .await
    .map_err(crate::app_error)?;

    let creds = json!({
        "warning": "Local demonstration credentials. Do not commit, do not reuse.",
        "adminUrl": app.config.public_url,
        "users": {
            "admin": {"email": "admin@demo.epiccms.test", "password": admin_password},
            "editor": {"email": "editor@demo.epiccms.test", "password": editor_password},
            "publisher": {"email": "publisher@demo.epiccms.test", "password": publisher_password}
        },
        "spaces": {"atelier": atelier.id, "studio": studio.id},
        "tokens": {"atelierDelivery": atelier_delivery.secret, "studioDelivery": studio_delivery.secret, "atelierMcp": mcp.secret},
        "contents": {"home": home.id, "services": services.id, "studioHome": st_home.id}
    });
    if let Some(parent) = Path::new(output).parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(output, serde_json::to_vec_pretty(&creds)?)?;
    // Demo sites read their public delivery token from a local, git-ignored config file.
    let _ = std::fs::write(
        "examples/demo-site/config.local.js",
        format!(
            "export default {{ cms: {:?}, space: \"atelier\", deliveryToken: {:?} }};\n",
            app.config.public_url, atelier_delivery.secret
        ),
    );
    let _ = std::fs::write(
        "examples/demo-ssr/config.local.json",
        serde_json::to_vec_pretty(
            &json!({"cms": app.config.public_url, "space": "studio", "deliveryToken": studio_delivery.secret}),
        )?,
    );
    println!("demo data created; credentials written to {output}");
    Ok(())
}
