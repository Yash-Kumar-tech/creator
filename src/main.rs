use clap::Parser;
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Parser, Debug)]
#[command(name = "creator")]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Base path where files/folders should be created
    #[arg(short, long, default_value = ".")]
    path: PathBuf,

    /// Optional template file (YAML) to use for structure
    #[arg(short, long)]
    template: Option<PathBuf>,

    /// Capture an existing directory structure into a template
    #[arg(short, long)]
    capture: Option<PathBuf>,

    /// Patterns to ignore during capture (e.g., "*.tmp", "node_modules/*")
    #[arg(short, long)]
    ignore: Vec<String>,

    /// Output file for the captured template (defaults to template.yaml)
    #[arg(short, long, default_value = "template.yaml")]
    output: PathBuf,

    /// List of file paths to create
    files: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TemplateItem {
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
}

fn create_item(base_path: &Path, path_str: &str, content: Option<&str>) {
    let target_path = base_path.join(path_str);

    // Ensure parent directories exist
    if let Some(parent) = target_path.parent() {
        if !parent.exists() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("Error creating directory {}: {}", parent.display(), e);
                return;
            }
        }
    }

    // Handle trailing slash to create directory only
    if path_str.ends_with('/') || path_str.ends_with('\\') {
        if !target_path.exists() {
            if let Err(e) = fs::create_dir_all(&target_path) {
                eprintln!("Error creating directory {}: {}", target_path.display(), e);
            } else {
                println!("Created directory: {}", target_path.display());
            }
        }
        return;
    }

    // Create the file and write content if provided
    if !target_path.exists() {
        match fs::File::create(&target_path) {
            Ok(mut file) => {
                println!("Created file: {}", target_path.display());
                if let Some(c) = content {
                    if let Err(e) = file.write_all(c.as_bytes()) {
                        eprintln!("Error writing content to {}: {}", target_path.display(), e);
                    }
                }
            }
            Err(e) => eprintln!("Error creating file {}: {}", target_path.display(), e),
        }
    } else {
        println!("File already exists, skipping: {}", target_path.display());
    }
}

fn capture_directory(source_path: &Path, output_file: &Path, ignore_patterns: &[String]) {
    let mut builder = GlobSetBuilder::new();
    
    // Default ignores
    let default_ignores = vec![".*", "*/.*", "target/*", "*/target/*"];
    for pattern in default_ignores.iter().chain(ignore_patterns.iter().map(|s| s.as_str())) {
        match Glob::new(pattern) {
            Ok(glob) => { builder.add(glob); }
            Err(e) => eprintln!("Warning: Invalid ignore pattern '{}': {}", pattern, e),
        }
    }

    let glob_set = builder.build().expect("Failed to build GlobSet");

    let mut items = Vec::new();

    for entry in WalkDir::new(source_path).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        
        if path == source_path {
            continue;
        }

        let relative_path = path.strip_prefix(source_path).unwrap();
        let mut path_str = relative_path.to_string_lossy().into_owned();
        
        // Convert to forward slashes for matching and template consistency
        let normalized_path = path_str.replace('\\', "/");

        if glob_set.is_match(&normalized_path) {
            continue;
        }

        let content = if entry.file_type().is_file() {
            // Only read content for files below a certain size (e.g., 1MB)
            if entry.metadata().map(|m| m.len() < 1024 * 1024).unwrap_or(false) {
                fs::read_to_string(path).ok()
            } else {
                None
            }
        } else {
            // Ensure directories end with / in the template
            let mut p = normalized_path.clone();
            if !p.ends_with('/') {
                p.push('/');
            }
            path_str = p;
            None
        };

        items.push(TemplateItem {
            path: normalized_path, // Use normalized path in template
            content,
        });
    }

    match serde_yaml::to_string(&items) {
        Ok(yaml) => {
            if let Err(e) = fs::write(output_file, yaml) {
                eprintln!("Error writing template to {}: {}", output_file.display(), e);
            } else {
                println!("Successfully captured template to: {}", output_file.display());
            }
        }
        Err(e) => eprintln!("Error serializing template to YAML: {}", e),
    }
}

fn main() {
    let args = Args::parse();

    // Handle Capture
    if let Some(source_dir) = args.capture {
        println!("Capturing structure from: {}", source_dir.display());
        capture_directory(&source_dir, &args.output, &args.ignore);
        return;
    }

    let base_path = if args.path.is_absolute() {
        args.path.clone()
    } else {
        std::env::current_dir().unwrap().join(&args.path)
    };

    println!("Creating project structure in: {}", base_path.display());

    // Process Template
    if let Some(template_path) = args.template {
        match fs::read_to_string(template_path) {
            Ok(content) => {
                let items: Result<Vec<TemplateItem>, _> = serde_yaml::from_str(&content);
                match items {
                    Ok(template_items) => {
                        for item in template_items {
                            create_item(&base_path, &item.path, item.content.as_deref());
                        }
                    }
                    Err(e) => eprintln!("Error parsing template YAML: {}", e),
                }
            }
            Err(e) => eprintln!("Error reading template file: {}", e),
        }
    }

    // Process Positional Arguments
    for file_path_str in args.files {
        create_item(&base_path, &file_path_str, None);
    }
}
