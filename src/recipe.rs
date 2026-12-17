use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct IngredientItem {
    pub id: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngredientGroup {
    pub title: Option<String>,
    pub items: Vec<IngredientItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeStep {
    pub number: usize,
    pub number_padded: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recipe {
    pub name: String,
    pub ingredients: Vec<String>,
    pub ingredient_groups: Vec<IngredientGroup>,
    pub ingredient_count: usize,
    pub steps: Vec<RecipeStep>,
    pub step_count: usize,
    pub text: String,
    pub preview: String,
    pub tags: Vec<String>,
    pub url_hook: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TagInfo {
    pub name: String,
    pub count: usize,
    pub active: bool,
}

#[derive(Debug, Serialize)]
pub struct RecipePageContext<'a> {
    pub page_title: String,
    pub recipe: &'a Recipe,
    pub related: Vec<&'a Recipe>,
    pub total_recipes: usize,
    pub query: String,
}

#[derive(Debug, Serialize)]
pub struct DirectoryContext<'a> {
    pub page_title: String,
    pub heading: String,
    pub subtitle: String,
    pub query: String,
    pub active_tag: Option<String>,
    pub is_all: bool,
    pub matches: Vec<&'a Recipe>,
    pub match_count: usize,
    pub total_recipes: usize,
    pub all_tags: Vec<TagInfo>,
}

#[derive(Debug, Serialize)]
pub struct NotFoundContext<'a> {
    pub page_title: String,
    pub requested: String,
    pub suggestions: Vec<&'a Recipe>,
    pub total_recipes: usize,
    pub query: String,
}

#[derive(Debug, FromForm)]
pub struct Query {
    pub q: String,
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn build_preview(steps: &[RecipeStep], ingredients: &[String]) -> String {
    let source = if let Some(first) = steps.first() {
        first.text.clone()
    } else {
        ingredients.join(", ")
    };

    const MAX_CHARS: usize = 138;
    if source.chars().count() <= MAX_CHARS {
        return source;
    }

    let mut cut = String::new();
    for word in source.split_whitespace() {
        let next_len = cut.chars().count() + word.chars().count() + usize::from(!cut.is_empty());
        if next_len > MAX_CHARS {
            break;
        }
        if !cut.is_empty() {
            cut.push(' ');
        }
        cut.push_str(word);
    }

    let trimmed = cut.trim_end_matches(|c: char| matches!(c, ',' | ';' | ':' | '-'));
    format!("{}…", trimmed)
}

pub fn build_recipe(contents: String) -> Recipe {
    let mut name = String::new();
    let mut raw_recipe_lines: Vec<String> = vec![];
    let mut tags: Vec<String> = vec![];
    let mut raw_ingredients: Vec<String> = vec![];
    let mut phase = 0;

    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.starts_with("Name:") {
            phase = 1;
            continue;
        } else if line.starts_with("Ingredients:") {
            phase = 2;
            continue;
        } else if line.starts_with("Recipe:") || line.starts_with("Recpie:") {
            phase = 3;
            continue;
        } else if line.starts_with("Tags:") {
            phase = 4;
            continue;
        }

        if line.is_empty() {
            if phase == 3 && !raw_recipe_lines.is_empty() {
                raw_recipe_lines.push(String::new());
            }
            continue;
        }

        match phase {
            1 => name = line.to_string(),
            2 => raw_ingredients.push(line.to_string()),
            3 => raw_recipe_lines.push(line.to_string()),
            4 => {
                for part in line.split(',') {
                    let tag = part.trim().to_lowercase();
                    if !tag.is_empty() && !tags.contains(&tag) {
                        tags.push(tag);
                    }
                }
            }
            _ => {}
        }
    }

    // Build structured ingredient groups (recognizing subheaders ending with ':')
    let mut ingredient_groups: Vec<IngredientGroup> = vec![];
    let mut flat_ingredients: Vec<String> = vec![];
    let mut next_ing_id = 0usize;

    for item in raw_ingredients {
        if item.ends_with(':') && item.len() > 1 {
            let title = capitalize_first(item.trim_end_matches(':').trim());
            ingredient_groups.push(IngredientGroup {
                title: Some(title),
                items: vec![],
            });
        } else {
            if ingredient_groups.is_empty() {
                ingredient_groups.push(IngredientGroup {
                    title: None,
                    items: vec![],
                });
            }
            flat_ingredients.push(item.clone());
            ingredient_groups.last_mut().unwrap().items.push(IngredientItem {
                id: next_ing_id,
                text: item,
            });
            next_ing_id += 1;
        }
    }
    ingredient_groups.retain(|g| !g.items.is_empty());

    // Build clean recipe steps, healing accidental mid-sentence line wraps
    let mut paragraphs: Vec<String> = vec![];
    let mut pending_blank = false;
    for line in raw_recipe_lines {
        if line.is_empty() {
            pending_blank = true;
            continue;
        }
        let should_join = if !pending_blank {
            if let Some(prev) = paragraphs.last() {
                !prev.ends_with('.')
                    && !prev.ends_with('!')
                    && !prev.ends_with('?')
                    && !prev.ends_with(':')
            } else {
                false
            }
        } else {
            false
        };

        if should_join {
            if let Some(prev) = paragraphs.last_mut() {
                prev.push(' ');
                prev.push_str(&line);
            }
        } else {
            paragraphs.push(line);
        }
        pending_blank = false;
    }

    let steps: Vec<RecipeStep> = paragraphs
        .iter()
        .enumerate()
        .map(|(idx, p)| RecipeStep {
            number: idx + 1,
            number_padded: format!("{:02}", idx + 1),
            text: p.clone(),
        })
        .collect();

    let preview = build_preview(&steps, &flat_ingredients);
    let ingredient_count = flat_ingredients.len();
    let step_count = steps.len();
    let text = paragraphs.join("\n\n");
    let url_hook = name.to_lowercase();

    Recipe {
        name,
        ingredients: flat_ingredients,
        ingredient_groups,
        ingredient_count,
        steps,
        step_count,
        text,
        preview,
        tags,
        url_hook,
    }
}
