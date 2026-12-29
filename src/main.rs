use std::net::SocketAddr;
use std::path::PathBuf;

use quadrant_focus::{app, open, AppState};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() {
    let db_path = std::env::var("QUADRANT_DB").unwrap_or_else(|_| "data/quadrant.db".into());
    if db_path != ":memory:" {
        if let Some(parent) = PathBuf::from(&db_path).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).expect("无法创建数据目录");
            }
        }
    }

    let conn = open(&db_path).expect("无法打开数据库");
    let state = AppState::new(conn);
    let port = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(47821);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr).await.expect("无法绑定端口");
    let bound = listener.local_addr().expect("无法读取监听端口");
    println!("象限专注已启动，数据文件：{db_path}");
    println!("QUADRANT_READY http://127.0.0.1:{}", bound.port());
    axum::serve(listener, app(state))
        .await
        .expect("服务异常退出");
}
