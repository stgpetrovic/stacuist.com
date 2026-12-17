#[macro_use]
extern crate rocket;

use indexmap::IndexMap;
use log::info;
use rand::seq::SliceRandom;
use rand::Rng;
use rocket::form::Form;
use rocket::http::Status;
use rocket::response::Redirect;
use rocket::{Request, State};
use rocket_dyn_templates::Template;
use std::collections::BTreeMap;
use std::fs;

mod recipe;

struct Config {
    recipes: IndexMap<String, recipe::Recipe>,
}

fn normalize_name(name: &str) -> String {
    name.to_lowercase()
        .replace('č', "c")
        .replace('ć', "c")
        .replace('š', "s")
        .replace('ž', "z")
        .replace('đ', "d")
        .replace('œ', "oe")
}

fn collect_tags(config: &Config, active_tag: Option<&str>) -> Vec<recipe::TagInfo> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for r in config.recipes.values() {
        for tag in &r.tags {
            *counts.entry(tag.clone()).or_insert(0) += 1;
        }
    }
    let mut tags: Vec<recipe::TagInfo> = counts
        .into_iter()
        .map(|(name, count)| recipe::TagInfo {
            active: active_tag.map(|a| a == name).unwrap_or(false),
            name,
            count,
        })
        .collect();
    tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    tags
}

fn pick_related<'a>(config: &'a Config, current: &recipe::Recipe, limit: usize) -> Vec<&'a recipe::Recipe> {
    let mut same_tag: Vec<&recipe::Recipe> = vec![];
    let mut others: Vec<&recipe::Recipe> = vec![];

    for r in config.recipes.values() {
        if r.url_hook == current.url_hook {
            continue;
        }
        let shares_tag = !current.tags.is_empty()
            && r.tags.iter().any(|t| current.tags.contains(t));
        if shares_tag {
            same_tag.push(r);
        } else {
            others.push(r);
        }
    }

    let mut rng = rand::thread_rng();
    same_tag.shuffle(&mut rng);
    others.shuffle(&mut rng);

    same_tag.into_iter().chain(others).take(limit).collect()
}

fn render_recipe_page(r: &recipe::Recipe, config: &Config) -> Template {
    let context = recipe::RecipePageContext {
        page_title: format!("{} — Šta ću ist?!", r.name),
        recipe: r,
        related: pick_related(config, r, 3),
        total_recipes: config.recipes.len(),
        query: String::new(),
    };
    Template::render("recipe", &context)
}

#[get("/recipe/<name>")]
fn recipe_name(name: &str, config: &State<Config>) -> Result<Template, (Status, Template)> {
    let found = config
        .recipes
        .get(name)
        .or_else(|| config.recipes.get(&name.to_lowercase()))
        .or_else(|| {
            let norm = normalize_name(name);
            config
                .recipes
                .values()
                .find(|r| normalize_name(&r.url_hook) == norm)
        });

    match found {
        Some(r) => Ok(render_recipe_page(r, config)),
        None => {
            let mut suggestions: Vec<&recipe::Recipe> = config.recipes.values().collect();
            let mut rng = rand::thread_rng();
            suggestions.shuffle(&mut rng);
            suggestions.truncate(3);

            let context = recipe::NotFoundContext {
                page_title: "Nema toga — Šta ću ist?!".to_string(),
                requested: name.to_string(),
                suggestions,
                total_recipes: config.recipes.len(),
                query: String::new(),
            };
            Err((Status::NotFound, Template::render("not_found", &context)))
        }
    }
}

#[post("/post_search", data = "<todo_form>")]
async fn post_search(todo_form: Form<recipe::Query>) -> Redirect {
    let query = todo_form.into_inner().q.trim().to_string();
    if query.is_empty() {
        Redirect::to(uri!(all_recipes))
    } else {
        Redirect::to(uri!(search_recipe(name = query)))
    }
}

#[get("/search")]
fn search_empty() -> Redirect {
    Redirect::to(uri!(all_recipes))
}

#[get("/search/<name>")]
fn search_recipe(name: &str, config: &State<Config>) -> Template {
    let needle = normalize_name(name.trim());
    let mut name_matches = Vec::new();
    let mut secondary_matches = Vec::new();

    for recipe in config.recipes.values() {
        if normalize_name(&recipe.name).contains(&needle) {
            name_matches.push(recipe);
        } else {
            let tag_hit = recipe
                .tags
                .iter()
                .any(|t| normalize_name(t).contains(&needle));
            let ing_hit = recipe
                .ingredients
                .iter()
                .any(|i| normalize_name(i).contains(&needle));
            if tag_hit || ing_hit {
                secondary_matches.push(recipe);
            }
        }
    }

    name_matches.extend(secondary_matches);
    let match_count = name_matches.len();

    let results = recipe::DirectoryContext {
        page_title: format!("Pretraga: {} — Šta ću ist?!", name),
        heading: format!("Rezultati za “{}”", name),
        subtitle: if match_count == 1 {
            "Nađen 1 recept (po nazivu, tagu ili sastojku)".to_string()
        } else {
            format!("Nađeno {} recepata (po nazivu, tagu ili sastojku)", match_count)
        },
        query: name.to_string(),
        active_tag: None,
        is_all: false,
        matches: name_matches,
        match_count,
        total_recipes: config.recipes.len(),
        all_tags: collect_tags(config, None),
    };
    Template::render("search", &results)
}

#[get("/recepti")]
fn all_recipes(config: &State<Config>) -> Template {
    let matches: Vec<&recipe::Recipe> = config.recipes.values().collect();
    let match_count = matches.len();
    let results = recipe::DirectoryContext {
        page_title: "Svi recepti — Šta ću ist?!".to_string(),
        heading: "Svi recepti".to_string(),
        subtitle: "Kućna arhiva bez priče o babi iz Toskane — samo spiza.".to_string(),
        query: String::new(),
        active_tag: None,
        is_all: true,
        matches,
        match_count,
        total_recipes: config.recipes.len(),
        all_tags: collect_tags(config, None),
    };
    Template::render("search", &results)
}

#[get("/tag/<tag>")]
fn by_tag(tag: &str, config: &State<Config>) -> Template {
    let needle = normalize_name(tag.trim());
    let matches: Vec<&recipe::Recipe> = config
        .recipes
        .values()
        .filter(|r| r.tags.iter().any(|t| normalize_name(t) == needle))
        .collect();
    let match_count = matches.len();
    let lower_tag = tag.trim().to_lowercase();

    let results = recipe::DirectoryContext {
        page_title: format!("#{} — Šta ću ist?!", lower_tag),
        heading: format!("Kategorija: {}", lower_tag),
        subtitle: if match_count == 1 {
            "1 recept u ovoj kategoriji".to_string()
        } else {
            format!("{} recepata u ovoj kategoriji", match_count)
        },
        query: String::new(),
        active_tag: Some(lower_tag.clone()),
        is_all: false,
        matches,
        match_count,
        total_recipes: config.recipes.len(),
        all_tags: collect_tags(config, Some(&lower_tag)),
    };
    Template::render("search", &results)
}

#[get("/random")]
fn random(config: &State<Config>) -> Template {
    let mut rng = rand::thread_rng();
    let idx = rng.gen_range(0..config.recipes.len());
    let (_, r) = config
        .recipes
        .get_index(idx)
        .expect("bug in random lookup");
    render_recipe_page(r, config)
}

#[get("/")]
fn default() -> Redirect {
    Redirect::to(uri!(random))
}

#[catch(404)]
fn not_found(req: &Request) -> Template {
    let config = req.rocket().state::<Config>().expect("Config state missing");
    let mut suggestions: Vec<&recipe::Recipe> = config.recipes.values().collect();
    let mut rng = rand::thread_rng();
    suggestions.shuffle(&mut rng);
    suggestions.truncate(3);

    let context = recipe::NotFoundContext {
        page_title: "Nema toga — Šta ću ist?!".to_string(),
        requested: req.uri().path().to_string(),
        suggestions,
        total_recipes: config.recipes.len(),
        query: String::new(),
    };
    Template::render("not_found", &context)
}

fn config() -> Config {
    let paths = fs::read_dir("recipes").unwrap();
    let mut parsed: Vec<recipe::Recipe> = vec![];

    for path in paths {
        let p = path.unwrap().path();
        if !p.is_file() {
            continue;
        }
        let recipe = recipe::build_recipe(
            fs::read_to_string(&p).expect("Something went wrong reading the file"),
        );
        info!("Parsing recipe: {}", recipe.name.to_lowercase());
        parsed.push(recipe);
    }

    parsed.sort_by(|a, b| normalize_name(&a.name).cmp(&normalize_name(&b.name)));

    let mut r = IndexMap::new();
    for recipe in parsed {
        r.insert(recipe.url_hook.clone(), recipe);
    }
    Config { recipes: r }
}

#[launch]
fn rocket() -> _ {
    rocket::build()
        .manage(config())
        .mount(
            "/",
            routes![
                recipe_name,
                random,
                search_empty,
                search_recipe,
                post_search,
                all_recipes,
                by_tag,
                default
            ],
        )
        .register("/", catchers![not_found])
        .attach(Template::fairing())
}
