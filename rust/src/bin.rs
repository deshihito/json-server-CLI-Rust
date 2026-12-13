use std::fs;
use std::io::Write;
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, SystemTime};

use clap::{Arg, ArgAction, Command};
use json_server::app::{create_app, AppOptions, CompatMode, HttpRequest};
use json_server::service::IdMode;
use json_server::store::Store;
use socket2::{Domain, Protocol, Socket, Type};
use tiny_http::{Header, Response, Server, StatusCode};

fn help_command() -> Command {
    Command::new("json-server")
        .version(env!("CARGO_PKG_VERSION"))
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(
            Arg::new("help")
                .long("help")
                .help("Show this message")
                .action(ArgAction::Help),
        )
        .arg(
            Arg::new("version")
                .long("version")
                .help("Show version number")
                .action(ArgAction::Version),
        )
        .arg(
            Arg::new("port")
                .short('p')
                .long("port")
                .env("PORT")
                .default_value("3000")
                .value_parser(clap::value_parser!(u16))
                .help("Port (default: 3000)"),
        )
        .arg(
            Arg::new("host")
                .short('h')
                .long("host")
                .env("HOST")
                .default_value("localhost")
                .help("Host (default: localhost)"),
        )
        .arg(
            Arg::new("static")
                .short('s')
                .long("static")
                .action(ArgAction::Append)
                .help("Static files directory (multiple allowed)"),
        )
        .arg(
            Arg::new("compat")
                .long("compat")
                .value_parser(["v0", "v1"])
                .help("Force compatibility generation: v0 preserves numeric ids and uses v0 response shapes; v1 stringifies ids and uses v1 shapes"),
        )
        .arg(
            Arg::new("watch")
                .short('w')
                .long("watch")
                .action(ArgAction::SetTrue)
                .help("Watch database file for changes (enabled by default, like json-server v1)"),
        )
        .arg(
            Arg::new("routes")
                .short('r')
                .long("routes")
                .help("Path to a v0-style routes JSON file"),
        )
        .arg(
            Arg::new("middlewares")
                .short('m')
                .long("middlewares")
                .action(ArgAction::Append)
                .help("Paths to v0 JavaScript middleware files"),
        )
        .arg(
            Arg::new("delay")
                .short('d')
                .long("delay")
                .value_parser(clap::value_parser!(u64))
                .help("Add delay to responses (ms)"),
        )
        .arg(
            Arg::new("read-only")
                .long("read-only")
                .visible_alias("ro")
                .action(ArgAction::SetTrue)
                .help("Allow only GET requests"),
        )
        .arg(
            Arg::new("file")
                .required(true)
                .help("db.json or db.json5 file"),
        )
}

struct Cli {
    file: PathBuf,
    port: u16,
    host: String,
    static_dirs: Vec<PathBuf>,
    compat: CompatMode,
    routes: Option<PathBuf>,
    middlewares: Vec<String>,
    delay_ms: u64,
    read_only: bool,
    watch_flag: bool,
}

fn parse_cli() -> Cli {
    let matches = help_command().get_matches();
    let file = PathBuf::from(matches.get_one::<String>("file").expect("required"));
    let compat = match matches.get_one::<String>("compat").map(String::as_str) {
        Some("v0") => CompatMode::V0,
        Some("v1") => CompatMode::V1,
        _ => CompatMode::Auto,
    };
    Cli {
        file,
        port: *matches.get_one::<u16>("port").unwrap_or(&3000),
        host: matches
            .get_one::<String>("host")
            .cloned()
            .unwrap_or_else(|| "localhost".to_string()),
        static_dirs: matches
            .get_many::<String>("static")
            .map(|values| values.map(PathBuf::from).collect())
            .unwrap_or_default(),
        compat,
        routes: matches.get_one::<String>("routes").map(PathBuf::from),
        middlewares: matches
            .get_many::<String>("middlewares")
            .map(|values| values.cloned().collect())
            .unwrap_or_default(),
        delay_ms: *matches.get_one::<u64>("delay").unwrap_or(&0),
        read_only: matches.get_flag("read-only"),
        watch_flag: matches.get_flag("watch"),
    }
}

fn main() {
    let cli = parse_cli();

    if cli.watch_flag {
        eprintln!("--watch/-w can be omitted, JSON Server 1+ watches for file changes by default");
    }
    if !cli.middlewares.is_empty() {
        eprintln!(
            "--middlewares requires executing JavaScript middleware files ({}), which the single-binary Rust port cannot do compatibly; refusing to start. Remove --middlewares or use upstream Node json-server for middleware execution.",
            cli.middlewares.join(", ")
        );
        std::process::exit(1);
    }

    if cli.compat == CompatMode::V0
        && cli
            .file
            .extension()
            .and_then(|extension| extension.to_str())
            == Some("json5")
    {
        eprintln!("Error: Unsupported source {}", cli.file.display());
        std::process::exit(1);
    }

    if !cli.file.exists() {
        eprintln!("File {} not found", cli.file.display());
        std::process::exit(1);
    }

    if fs::read_to_string(&cli.file)
        .map(|contents| contents.trim().is_empty())
        .unwrap_or(false)
    {
        if let Err(error) = fs::write(&cli.file, "{}") {
            eprintln!(
                "Could not initialize empty file {}: {}",
                cli.file.display(),
                error
            );
            std::process::exit(1);
        }
    }

    let id_mode = match cli.compat {
        CompatMode::V0 => IdMode::Preserve,
        CompatMode::Auto | CompatMode::V1 => IdMode::String,
    };

    let store = match Store::load(&cli.file, id_mode) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("Error parsing {}: {}", cli.file.display(), error);
            std::process::exit(1);
        }
    };

    let routes = match &cli.routes {
        Some(path) => match load_routes(path) {
            Ok(routes) => routes,
            Err(error) => {
                eprintln!("Error loading routes {}: {}", path.display(), error);
                std::process::exit(1);
            }
        },
        None => Vec::new(),
    };

    let mut static_dirs = Vec::new();
    let public = PathBuf::from("public");
    if public.is_dir() {
        static_dirs.push(public);
    }
    static_dirs.extend(cli.static_dirs.iter().map(|path| {
        if path.is_absolute() {
            path.clone()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(path)
        }
    }));

    let store = Arc::new(RwLock::new(store));
    let app = Arc::new(create_app(
        Arc::clone(&store),
        AppOptions {
            static_dirs,
            compat: cli.compat,
            read_only: cli.read_only,
            delay_ms: cli.delay_ms,
            routes,
        },
    ));

    start_watcher(cli.file.clone(), Arc::clone(&store));

    let address = format!("{}:{}", cli.host, cli.port);
    let socket_addresses = match address.to_socket_addrs() {
        Ok(addresses) => addresses.collect::<Vec<_>>(),
        Err(error) => {
            eprintln!("Could not resolve {}: {}", address, error);
            std::process::exit(1);
        }
    };
    if socket_addresses.is_empty() {
        eprintln!("Could not resolve host {}", cli.host);
        std::process::exit(1);
    }

    let mut servers = Vec::new();
    let mut unique_addresses = Vec::new();
    for socket_address in socket_addresses {
        if unique_addresses.contains(&socket_address) {
            continue;
        }
        unique_addresses.push(socket_address);
        let listener = match bind_tcp_listener(socket_address) {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("Cannot bind to {}: {}", socket_address, error);
                continue;
            }
        };
        match Server::from_listener(listener, None) {
            Ok(server) => servers.push(server),
            Err(error) => eprintln!("Cannot bind to {}: {}", socket_address, error),
        }
    }
    if servers.is_empty() {
        eprintln!("Cannot bind to {}", address);
        std::process::exit(1);
    }

    print_startup(&cli, &store);

    let main_server = servers.pop().expect("at least one server was checked");
    for server in servers {
        let app = Arc::clone(&app);
        thread::spawn(move || serve_requests(server, app));
    }
    serve_requests(main_server, app);
}

fn serve_requests(server: Server, app: Arc<json_server::app::App>) {
    for mut request in server.incoming_requests() {
        let app = Arc::clone(&app);
        thread::spawn(move || {
            let url = request.url().to_string();
            let method = request.method().to_string();
            let mut body = Vec::new();
            let _ = request.as_reader().read_to_end(&mut body);
            let mut http_request = HttpRequest::new(&method, &url, body);
            for header in request.headers() {
                http_request =
                    http_request.header(header.field.as_str().as_ref(), header.value.as_str());
            }

            let head_request = http_request.clone();
            let response = app.handle(http_request);
            if method == "HEAD" && app.use_unframed_head_response(&head_request, &response) {
                let _ = respond_raw_head(request, response);
                return;
            }
            let mut tiny_response =
                Response::from_data(response.body).with_status_code(response.status);
            for (name, value) in response.headers {
                if let Ok(header) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
                    tiny_response.add_header(header);
                }
            }
            let _ = request.respond(tiny_response);
        });
    }
}

fn respond_raw_head(
    request: tiny_http::Request,
    response: json_server::app::HttpResponse,
) -> std::io::Result<()> {
    let mut writer = request.into_writer();
    let status = StatusCode(response.status);
    write!(
        writer,
        "HTTP/1.1 {} {}\r\n",
        status.0,
        status.default_reason_phrase()
    )?;
    for (name, value) in response.headers {
        write!(writer, "{}: {}\r\n", name, value)?;
    }
    write!(
        writer,
        "Date: {}\r\nConnection: keep-alive\r\nKeep-Alive: timeout=5\r\n",
        httpdate::fmt_http_date(SystemTime::now())
    )?;
    writer.write_all(b"\r\n")?;
    writer.flush()
}

fn bind_tcp_listener(address: std::net::SocketAddr) -> std::io::Result<std::net::TcpListener> {
    let domain = if address.is_ipv4() {
        Domain::IPV4
    } else {
        Domain::IPV6
    };
    let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_reuse_address(true)?;
    let _ = socket.set_tcp_nodelay(true);
    socket.bind(&address.into())?;
    socket.listen(128)?;
    Ok(socket.into())
}

fn load_routes(path: &Path) -> Result<Vec<(String, String)>, String> {
    let contents = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let value =
        serde_json::from_str::<serde_json::Value>(&contents).map_err(|error| error.to_string())?;
    let object = value
        .as_object()
        .ok_or_else(|| "routes file must contain a JSON object".to_string())?;
    object
        .iter()
        .map(|(key, value)| {
            value
                .as_str()
                .map(|value| (key.clone(), value.to_string()))
                .ok_or_else(|| format!("route {} must have a string value", key))
        })
        .collect()
}

fn start_watcher(file: PathBuf, store: Arc<RwLock<Store>>) {
    thread::spawn(move || {
        let mut last_modified = fs::metadata(&file)
            .and_then(|metadata| metadata.modified())
            .ok();
        let mut last_len = fs::metadata(&file)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        loop {
            thread::sleep(Duration::from_millis(250));
            let metadata = match fs::metadata(&file) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            let modified = metadata.modified().ok();
            let len = metadata.len();
            if modified == last_modified && len == last_len {
                continue;
            }
            // Writes often update mtime before the final rename is visible. A
            // tiny quiet period makes reloads much more deterministic.
            thread::sleep(Duration::from_millis(30));
            last_modified = modified;
            last_len = len;
            let changed = {
                let mut guard = store
                    .write()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                match guard.reload() {
                    Ok(changed) => changed,
                    Err(error) => {
                        eprintln!("\nError parsing {}\n{}", file.display(), error);
                        false
                    }
                }
            };
            if changed {
                let guard = store
                    .read()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                print_endpoints(&guard.data_keys(), &file);
            }
        }
    });
}

trait DataKeys {
    fn data_keys(&self) -> Vec<String>;
}

impl DataKeys for Store {
    fn data_keys(&self) -> Vec<String> {
        self.data.keys().cloned().collect()
    }
}

fn print_startup(cli: &Cli, store: &Arc<RwLock<Store>>) {
    println!("JSON Server started on PORT :{}", cli.port);
    println!("Press CTRL-C to stop");
    println!("Watching {}...", cli.file.display());
    println!();
    println!("Index:");
    println!("http://localhost:{}/", cli.port);
    println!();
    println!("Static files:");
    println!("Serving ./public directory if it exists");
    println!();
    let guard = store
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    print_endpoints(&guard.data_keys(), &cli.file);
}

fn print_endpoints(keys: &[String], file: &Path) {
    println!("Endpoints:");
    if keys.is_empty() {
        println!(
            "No endpoints found, try adding some data to {}",
            file.display()
        );
    } else {
        for key in keys {
            println!("  /{}", key);
        }
    }
}
