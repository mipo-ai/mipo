use super::*;
use crate::vault::crypto::SymmetricKey;
use crate::vault::keys::KeySource;
use std::io::BufWriter;

#[cfg(unix)]
use std::os::unix::net::UnixStream;

fn build_test_sdk_server(dir: &Path) -> (PlatformSdkServer, SharedVault) {
    let vault: SharedVault = Arc::new(crate::vault::Vault::new(
        dir.join("vault").join("vault.db"),
        KeySource::Ephemeral {
            key: SymmetricKey::random().unwrap(),
        },
    ));
    vault.unlock().unwrap();
    vault
        .with_store(|store| store.meta_set("sync.enabled", "1"))
        .unwrap();

    let client = Arc::new(Mutex::new(MemoryClient::new()));
    let hub = crate::desktop_hub::DesktopHub::new_with_stdout(Arc::new(Mutex::new(BufWriter::new(
        std::io::stdout(),
    ))));
    let relay = Arc::new(DeviceRelay::new(hub, vault.clone(), client.clone()));
    let sock = dir.join("sdk.sock").to_string_lossy().into_owned();
    let server = PlatformSdkServer::start(
        dir.to_path_buf(),
        Some(sock),
        vault.clone(),
        client,
        relay,
    )
    .expect("start platform sdk server");
    (server, vault)
}

#[cfg(unix)]
fn rpc_call(stream: &mut UnixStream, reader: &mut BufReader<UnixStream>, req: Value) -> Value {
    writeln!(stream, "{req}").unwrap();
    stream.flush().unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    serde_json::from_str(line.trim()).expect("valid json-rpc response")
}

#[cfg(unix)]
#[test]
fn sdk_enforces_default_deny_app_isolation_secrets_memory_scopes_and_events() {
    let tmp = tempfile::tempdir().unwrap();
    let prev_browser = std::env::var_os("MIPO_BROWSER_USER_DATA");
    let prev_mem = std::env::var_os("MIPO_MEMORY_HOME");
    unsafe {
        std::env::set_var("MIPO_BROWSER_USER_DATA", tmp.path().join("browser"));
        std::env::set_var("MIPO_MEMORY_HOME", tmp.path().join("mem"));
    }
    let (server, _vault) = build_test_sdk_server(tmp.path());
    let endpoint = server.endpoint_info()["endpoint"].as_str().unwrap().to_owned();

    // Discovery file written with valid endpoint
    let disc: Value = serde_json::from_slice(
        &fs::read(tmp.path().join("platform/sdk-endpoint.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(disc["endpoint"], endpoint);
    assert_eq!(disc["protocol"], "jsonrpc-2.0");

    let grant_a = grants::ensure_app_grant(tmp.path(), "com.mipo.concat").unwrap();
    let grant_b = grants::ensure_app_grant(tmp.path(), "com.mipo.photo").unwrap();

    // Connect App A
    let mut stream_a = UnixStream::connect(&endpoint).unwrap();
    let mut reader_a = BufReader::new(stream_a.try_clone().unwrap());

    // 1. Unauthenticated request rejected
    let unauth = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":1,"method":"mipo.auth.status","params":{}}),
    );
    assert_eq!(unauth["error"]["data"]["errorCode"], "AUTH_REQUIRED");

    // 2. Handshake succeeds
    let hs = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":2,"method":"mipo.auth.handshake","params":{"app_id":"com.mipo.concat","token":grant_a.token}}),
    );
    assert_eq!(hs["result"]["ok"], true);
    assert_eq!(hs["result"]["appId"], "com.mipo.concat");

    // 3. Default-deny: memory.write & secrets.app & memory.read denied initially
    let denied_mem = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":3,"method":"mipo.memory.create","params":{"type":"preference","content":"1080p MP4"}}),
    );
    assert_eq!(denied_mem["error"]["data"]["errorCode"], "PERMISSION_DENIED");
    assert_eq!(denied_mem["error"]["data"]["permission"], "memory.write");

    let denied_sec = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":4,"method":"mipo.secrets.set","params":{"key":"api","value":"shhh"}}),
    );
    assert_eq!(denied_sec["error"]["data"]["errorCode"], "PERMISSION_DENIED");

    // 4. Grant memory.write + memory.read (scoped to project 'video') + secrets.app + events.publish + notifications.send to App A
    let mut updates = BTreeMap::new();
    updates.insert("memory.read".into(), true);
    updates.insert("memory.write".into(), true);
    updates.insert("secrets.app".into(), true);
    updates.insert("events.publish".into(), true);
    updates.insert("notifications.send".into(), true);
    grants::set_app_permissions(
        tmp.path(),
        "com.mipo.concat",
        &updates,
        Some(grants::MemoryScopes {
            projects: vec!["video".into()],
            kinds: vec![],
        }),
    )
    .unwrap();

    // Writing to unauthorized project is rejected by scope
    let bad_scope = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":5,"method":"mipo.memory.create","params":{"project":"finance","type":"preference","content":"secret"}}),
    );
    assert_eq!(bad_scope["error"]["data"]["errorCode"], "PERMISSION_DENIED");

    // Writing to authorized project 'video' succeeds and attributes source_agent=com.mipo.concat
    let created = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":6,"method":"mipo.memory.create","params":{"project":"video","type":"preference","content":"User prefers 1080p MP4 export"}}),
    );
    assert!(created["error"].is_null(), "unexpected error: {created}");
    assert_eq!(created["result"]["record"]["source_agent"], "com.mipo.concat");

    // Search returns the created memory
    let found = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":7,"method":"mipo.memory.search","params":{"query":"1080p"}}),
    );
    assert!(found["error"].is_null(), "unexpected search error: {found}");
    let items = found["result"]["results"].as_array().unwrap();
    assert_eq!(items.len(), 1);

    // 5. App A storage & files & encrypted secrets are strictly isolated from App B
    let set_kv = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":8,"method":"mipo.storage.set","params":{"key":"fps","value":60}}),
    );
    assert_eq!(set_kv["result"]["ok"], true);

    let write_file = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":9,"method":"mipo.files.write","params":{"path":"projects/demo.txt","content":"timeline-v1"}}),
    );
    assert_eq!(write_file["result"]["ok"], true);

    // Traversal rejected
    let bad_path = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":10,"method":"mipo.files.read","params":{"path":"../../platform/app-grants.json"}}),
    );
    assert_eq!(bad_path["error"]["data"]["errorCode"], "PATH_DENIED");

    // Secret encrypted on disk (never plaintext!) and round-trips cleanly
    let sec_set = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":11,"method":"mipo.secrets.set","params":{"key":"render_token","value":"super-secret-xyz"}}),
    );
    assert_eq!(sec_set["result"]["ok"], true);
    let raw_disk = fs::read_to_string(
        tmp.path().join("app-data/shared/com.mipo.concat/secrets.enc.json"),
    )
    .unwrap();
    assert!(!raw_disk.contains("super-secret-xyz"), "secret must be encrypted at rest");
    let sec_get = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":12,"method":"mipo.secrets.get","params":{"key":"render_token"}}),
    );
    assert_eq!(sec_get["result"]["value"], "super-secret-xyz");

    // Connect App B (Photo) and verify isolation + live pub/sub events
    let mut stream_b = UnixStream::connect(&endpoint).unwrap();
    let mut reader_b = BufReader::new(stream_b.try_clone().unwrap());
    let hs_b = rpc_call(
        &mut stream_b,
        &mut reader_b,
        json!({"jsonrpc":"2.0","id":1,"method":"mipo.auth.handshake","params":{"app_id":"com.mipo.photo","token":grant_b.token}}),
    );
    assert_eq!(hs_b["result"]["ok"], true);

    let b_kv = rpc_call(
        &mut stream_b,
        &mut reader_b,
        json!({"jsonrpc":"2.0","id":2,"method":"mipo.storage.get","params":{"key":"fps"}}),
    );
    assert_eq!(b_kv["result"]["found"], false);

    // Subscribe App B to app.notification and have App A send a notification
    let sub_b = rpc_call(
        &mut stream_b,
        &mut reader_b,
        json!({"jsonrpc":"2.0","id":3,"method":"mipo.events.subscribe","params":{"topic":"app.notification"}}),
    );
    assert_eq!(sub_b["result"]["ok"], true);

    let notif = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":13,"method":"mipo.notifications.send","params":{"title":"Export Done","body":"demo.mp4 ready"}}),
    );
    assert_eq!(notif["result"]["ok"], true);
    assert_eq!(notif["result"]["delivered"], 1);

    let mut pushed_line = String::new();
    reader_b.read_line(&mut pushed_line).unwrap();
    let pushed: Value = serde_json::from_str(pushed_line.trim()).unwrap();
    assert_eq!(pushed["method"], "mipo.event");
    assert_eq!(pushed["params"]["topic"], "app.notification");
    assert_eq!(pushed["params"]["source"], "com.mipo.concat");
    assert_eq!(pushed["params"]["payload"]["title"], "Export Done");

    server.stop();
    unsafe {
        match prev_browser {
            Some(v) => std::env::set_var("MIPO_BROWSER_USER_DATA", v),
            None => std::env::remove_var("MIPO_BROWSER_USER_DATA"),
        }
        match prev_mem {
            Some(v) => std::env::set_var("MIPO_MEMORY_HOME", v),
            None => std::env::remove_var("MIPO_MEMORY_HOME"),
        }
    }
}

#[cfg(unix)]
#[test]
fn sdk_v2_primitives_process_net_granted_files_and_dynamic_mcp() {
    use std::io::Read;
    use std::net::TcpListener;

    let tmp = tempfile::tempdir().unwrap();
    let prev_browser = std::env::var_os("MIPO_BROWSER_USER_DATA");
    let prev_mem = std::env::var_os("MIPO_MEMORY_HOME");
    let prev_root = std::env::var_os("MIPO_DATA_ROOT");
    unsafe {
        std::env::set_var("MIPO_BROWSER_USER_DATA", tmp.path().join("browser"));
        std::env::set_var("MIPO_MEMORY_HOME", tmp.path().join("mem"));
        std::env::set_var("MIPO_DATA_ROOT", tmp.path());
    }

    let (server, _vault) = build_test_sdk_server(tmp.path());
    let endpoint = server.endpoint_info()["endpoint"].as_str().unwrap().to_owned();
    assert_eq!(server.endpoint_info()["apiVersion"], "2");

    let grant_a = grants::ensure_app_grant(tmp.path(), "com.mipo.sidecar_a").unwrap();
    let grant_b = grants::ensure_app_grant(tmp.path(), "com.mipo.caller_b").unwrap();

    let mut stream_a = UnixStream::connect(&endpoint).unwrap();
    let mut reader_a = BufReader::new(stream_a.try_clone().unwrap());
    let hs_a = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":1,"method":"mipo.auth.handshake","params":{"app_id":"com.mipo.sidecar_a","token":grant_a.token}}),
    );
    assert_eq!(hs_a["result"]["ok"], true);
    assert_eq!(hs_a["result"]["apiVersion"], "2");

    // 1. Default-deny enforced on all new SDK v2 primitives
    let denied_proc = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":2,"method":"mipo.process.which","params":{"program":"sh"}}),
    );
    assert_eq!(denied_proc["error"]["data"]["errorCode"], "PERMISSION_DENIED");
    assert_eq!(denied_proc["error"]["data"]["permission"], "process.spawn");

    let denied_net = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":3,"method":"mipo.net.tcp_probe","params":{"host":"127.0.0.1","port":80}}),
    );
    assert_eq!(denied_net["error"]["data"]["errorCode"], "PERMISSION_DENIED");

    let denied_reg = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":4,"method":"mipo.mcp.register_tools","params":{"tools":[]}}),
    );
    assert_eq!(denied_reg["error"]["data"]["errorCode"], "PERMISSION_DENIED");

    // Grant all SDK v2 capabilities to App A
    let mut updates_a = BTreeMap::new();
    updates_a.insert("process.spawn".into(), true);
    updates_a.insert("network.access".into(), true);
    updates_a.insert("files.user_selected".into(), true);
    updates_a.insert("mcp.register_tools".into(), true);
    grants::set_app_permissions(tmp.path(), "com.mipo.sidecar_a", &updates_a, None).unwrap();

    // 2. mipo.process.{which,spawn,write,list,kill} + stdout/exit event streaming
    let which_res = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":5,"method":"mipo.process.which","params":{"program":"cat"}}),
    );
    assert_eq!(which_res["result"]["found"], true);

    let spawn_res = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":6,"method":"mipo.process.spawn","params":{"program":"cat","stdinPipe":true}}),
    );
    assert_eq!(spawn_res["result"]["ok"], true);
    let proc_id = spawn_res["result"]["procId"].as_str().unwrap().to_owned();

    let list_res = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":7,"method":"mipo.process.list","params":{}}),
    );
    assert_eq!(list_res["result"]["count"], 1);

    let write_res = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":8,"method":"mipo.process.write","params":{"procId":proc_id,"data":"hello-v2\n","eof":true}}),
    );
    assert_eq!(write_res["result"]["ok"], true);

    let mut saw_stdout = false;
    let mut saw_exit = false;
    for _ in 0..8 {
        let mut line = String::new();
        reader_a.read_line(&mut line).unwrap();
        let ev: Value = serde_json::from_str(line.trim()).unwrap();
        if ev["method"] == "mipo.event" {
            let topic = ev["params"]["topic"].as_str().unwrap_or("");
            if topic == "process.stdout" && ev["params"]["payload"]["chunk"].as_str().unwrap_or("").contains("hello-v2") {
                saw_stdout = true;
            }
            if topic == "process.exit" && ev["params"]["payload"]["exitCode"] == 0 {
                saw_exit = true;
            }
            if saw_stdout && saw_exit {
                break;
            }
        }
    }
    assert!(saw_stdout, "expected process.stdout event");
    assert!(saw_exit, "expected process.exit event");

    // 3. mipo.files.{grant_dir,write_granted,read_granted,list_granted}
    let user_dir = tmp.path().join("user_project");
    fs::create_dir_all(&user_dir).unwrap();
    let grant_res = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":9,"method":"mipo.files.grant_dir","params":{"path":user_dir.to_string_lossy()}}),
    );
    assert_eq!(grant_res["result"]["ok"], true);
    let grant_id = grant_res["result"]["grantId"].as_str().unwrap().to_owned();

    let w_granted = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":10,"method":"mipo.files.write_granted","params":{"grantId":grant_id,"path":"sub/hello.txt","content":"sdk-v2-granted"}}),
    );
    assert_eq!(w_granted["result"]["ok"], true);

    let r_granted = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":11,"method":"mipo.files.read_granted","params":{"grantId":grant_id,"path":"sub/hello.txt"}}),
    );
    assert_eq!(r_granted["result"]["content"], "sdk-v2-granted");

    let esc_granted = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":12,"method":"mipo.files.read_granted","params":{"grantId":grant_id,"path":"../platform/app-grants.json"}}),
    );
    assert_eq!(esc_granted["error"]["data"]["errorCode"], "PATH_DENIED");

    // 4. mipo.net.{tcp_probe,request,download} against a real local HTTP server
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let http_port = listener.local_addr().unwrap().port();
    let http_thread = thread::spawn(move || {
        for _ in 0..3 {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut req_buf = [0u8; 1024];
                let n = sock.read(&mut req_buf).unwrap_or(0);
                if n > 0 {
                    let body = b"mipo-sdk-net-ok";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes());
                    let _ = sock.write_all(body);
                    let _ = sock.flush();
                }
            }
        }
    });

    let probe = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":13,"method":"mipo.net.tcp_probe","params":{"host":"127.0.0.1","port":http_port}}),
    );
    assert_eq!(probe["result"]["reachable"], true);

    let http_url = format!("http://127.0.0.1:{http_port}/ping");
    let net_req = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":14,"method":"mipo.net.request","params":{"url":http_url}}),
    );
    assert_eq!(net_req["result"]["status"], 200);
    assert_eq!(net_req["result"]["body"], "mipo-sdk-net-ok");

    let net_dl = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":15,"method":"mipo.net.download","params":{"url":http_url,"path":"downloads/ping.txt"}}),
    );
    assert_eq!(net_dl["result"]["ok"], true);
    assert_eq!(net_dl["result"]["bytes"], 15);
    assert_eq!(
        fs::read_to_string(net_dl["result"]["path"].as_str().unwrap()).unwrap(),
        "mipo-sdk-net-ok"
    );
    let _ = http_thread.join();

    // 5. mipo.mcp.register_tools + bidirectional mipo.app.invoke -> mipo.app.invoke.reply
    let reg = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({
            "jsonrpc":"2.0",
            "id":16,
            "method":"mipo.mcp.register_tools",
            "params":{
                "tools":[{"name":"demo_echo","description":"Echoes message","access":"read"}]
            }
        }),
    );
    assert_eq!(reg["result"]["registered"], 1);
    assert_eq!(server.dynamic_mcp_tools().len(), 1);

    let mut updates_b = BTreeMap::new();
    updates_b.insert("mcp.invoke".into(), true);
    grants::set_app_permissions(tmp.path(), "com.mipo.caller_b", &updates_b, None).unwrap();

    let ep_clone = endpoint.clone();
    let tok_b = grant_b.token.clone();
    let caller_thread = thread::spawn(move || {
        let mut sb = UnixStream::connect(&ep_clone).unwrap();
        let mut rb = BufReader::new(sb.try_clone().unwrap());
        let hs = rpc_call(
            &mut sb,
            &mut rb,
            json!({"jsonrpc":"2.0","id":1,"method":"mipo.auth.handshake","params":{"app_id":"com.mipo.caller_b","token":tok_b}}),
        );
        assert_eq!(hs["result"]["ok"], true);
        rpc_call(
            &mut sb,
            &mut rb,
            json!({"jsonrpc":"2.0","id":2,"method":"mipo.mcp.call_tool","params":{"name":"demo_echo","arguments":{"msg":"ping42"}}}),
        )
    });

    // App A receives `mipo.app.invoke` and sends `mipo.app.invoke.reply`
    let mut inv_line = String::new();
    reader_a.read_line(&mut inv_line).unwrap();
    let inv: Value = serde_json::from_str(inv_line.trim()).unwrap();
    assert_eq!(inv["method"], "mipo.app.invoke");
    let req_id = inv["params"]["requestId"].as_str().unwrap().to_owned();
    let msg = inv["params"]["arguments"]["msg"].as_str().unwrap().to_owned();

    let reply_ack = rpc_call(
        &mut stream_a,
        &mut reader_a,
        json!({"jsonrpc":"2.0","id":17,"method":"mipo.app.invoke.reply","params":{"requestId":req_id,"ok":true,"result":{"echoed":msg}}}),
    );
    assert_eq!(reply_ack["result"]["matched"], true);

    let caller_res = caller_thread.join().unwrap();
    assert_eq!(caller_res["result"]["ok"], true);
    assert_eq!(caller_res["result"]["result"]["echoed"], "ping42");

    // Closing App A automatically unregisters its dynamic MCP tools
    drop(reader_a);
    drop(stream_a);
    for _ in 0..30 {
        if server.dynamic_mcp_tools().is_empty() {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(server.dynamic_mcp_tools().is_empty());

    server.stop();
    unsafe {
        match prev_browser {
            Some(v) => std::env::set_var("MIPO_BROWSER_USER_DATA", v),
            None => std::env::remove_var("MIPO_BROWSER_USER_DATA"),
        }
        match prev_mem {
            Some(v) => std::env::set_var("MIPO_MEMORY_HOME", v),
            None => std::env::remove_var("MIPO_MEMORY_HOME"),
        }
        match prev_root {
            Some(v) => std::env::set_var("MIPO_DATA_ROOT", v),
            None => std::env::remove_var("MIPO_DATA_ROOT"),
        }
    }
}
