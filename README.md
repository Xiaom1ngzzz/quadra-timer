# 象限专注

一款四象限待办工具。每件事都可以反复开始和暂停计时，系统会把多段专注时间累加起来，并按象限、日期和事项做统计。

## 能做什么

- 首页按时间查看待办清单：已逾期、今天、明天、以后、未安排
- 清单里用颜色区分象限；四象限页可以分别查看每个象限里的事项
- 把事项放进四个象限：重要且紧急、重要不紧急、紧急不重要、不重要不紧急
- 给任意未完成事项开始计时；暂停后再开，会记成新的一段
- 同一时间只保留一段进行中的计时，开始另一件事时会自动结束上一段
- 查看今日、本周、本月和全部的专注时长、计时段数、完成情况和事项排行

## 本地运行

需要 Rust 1.85 或更新版本。

```bash
cargo run
```

浏览器打开应用后即可使用。数据默认写在 `data/quadrant.db`。

电脑端样式在 `static/desktop.css`，手机端样式在 `static/mobile.css`。编译时只会打包其中一份：Linux 桌面包使用 `--features desktop`，安卓包使用 `--features mobile`。不指定时按目标系统自动选择。在电脑上预览手机端样式：

```bash
cargo run --features mobile
```

常用环境变量：

- `PORT`：监听端口，默认 `47821`
- `QUADRANT_DB`：SQLite 文件路径，默认 `data/quadrant.db`

## 测试

```bash
cargo test
```

## 安装包

Linux 桌面（当前这台 Ubuntu 电脑）：

```bash
sh packaging/build-linux-deb.sh
sudo apt install ./dist/quadrant-focus_0.1.4_amd64.deb
```

安装后在应用列表打开「象限专注」。它会打开自己的窗口，数据保存在 `~/.local/share/quadrant-focus/quadrant.db`。如果之前装过旧版本，再执行一次上面的安装命令即可升级，然后关掉窗口重新打开。

华为手机安装 `dist/quadrant-focus-huawei-arm64.apk`。把这个文件发到手机上，用文件管理打开并允许安装。应用数据只保存在手机里。若系统是不能安装安卓 APK 的纯血鸿蒙，这个安装包不能直接使用。

重新打包安卓安装包：

```bash
sh packaging/build-android-apk.sh
```

## 自动发布

给 `master` 上已推送的提交打一个 `v主版本.次版本.修订号` 格式的标签并推送，GitHub Actions 会自动测试、打包两个安装包并发布到 Releases：

```bash
git tag v0.1.5
git push github v0.1.5
```

安装包的版本号直接取自标签，不用手动修改打包脚本。更新说明根据上个版本以来的提交自动生成。流程定义在 `.github/workflows/release.yml`。

仓库需要配置两个 Actions Secrets，用来给 APK 签名。请一直使用同一个密钥，否则新版本无法覆盖安装旧版本：

- `ANDROID_KEYSTORE_BASE64`：`dist/quadrant-focus.jks` 的 Base64 内容
- `ANDROID_KEYSTORE_PASSWORD`：该密钥的密码

