package cn.quadrant.focus;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.view.ViewGroup;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.widget.FrameLayout;
import android.widget.TextView;

import java.io.BufferedReader;
import java.io.File;
import java.io.InputStreamReader;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.URL;

public class MainActivity extends Activity {
    private WebView webView;
    private Process server;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        FrameLayout root = new FrameLayout(this);
        int paper = Color.rgb(0xF3, 0xEF, 0xE6);
        root.setBackgroundColor(paper);
        TextView loading = new TextView(this);
        loading.setText("正在打开象限专注…");
        loading.setTextSize(18);
        loading.setPadding(48, 72, 48, 48);
        root.addView(loading, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));

        webView = new WebView(this);
        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        settings.setSupportZoom(false);
        settings.setBuiltInZoomControls(false);
        // Keep the layout stable when the system font size is enlarged.
        settings.setTextZoom(100);
        webView.setBackgroundColor(paper);
        // Without a WebChromeClient, window.confirm() always returns false.
        webView.setWebChromeClient(new WebChromeClient());
        webView.setVisibility(WebView.GONE);
        root.addView(webView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));
        setContentView(root);

        new Thread(new Runnable() {
            @Override
            public void run() {
                startServer(loading);
            }
        }, "quadrant-server").start();
    }

    private void startServer(TextView loading) {
        try {
            int port = freePort();
            File binary = new File(getApplicationInfo().nativeLibraryDir, "libquadrantfocus.so");
            File db = new File(getFilesDir(), "quadrant.db");
            ProcessBuilder builder = new ProcessBuilder(binary.getAbsolutePath());
            builder.environment().put("PORT", Integer.toString(port));
            builder.environment().put("QUADRANT_DB", db.getAbsolutePath());
            builder.redirectErrorStream(true);
            server = builder.start();
            drain(server);
            waitUntilReady(port);
            final int readyPort = port;
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    loading.setVisibility(TextView.GONE);
                    webView.setVisibility(WebView.VISIBLE);
                    webView.loadUrl("http://127.0.0.1:" + readyPort + "/");
                }
            });
        } catch (Exception error) {
            final String message = error.getMessage();
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    loading.setText("打不开象限专注：" + message);
                }
            });
        }
    }

    private static int freePort() throws Exception {
        ServerSocket socket = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"));
        int port = socket.getLocalPort();
        socket.close();
        return port;
    }

    private static void drain(Process process) {
        Thread reader = new Thread(new Runnable() {
            @Override
            public void run() {
                try {
                    BufferedReader input = new BufferedReader(new InputStreamReader(process.getInputStream()));
                    while (input.readLine() != null) {
                        // Keep the child process from blocking on a full pipe.
                    }
                    input.close();
                } catch (Exception ignored) {
                }
            }
        }, "quadrant-log");
        reader.setDaemon(true);
        reader.start();
    }

    private static void waitUntilReady(int port) throws Exception {
        URL url = new URL("http://127.0.0.1:" + port + "/api/board?tz_offset=0");
        Exception last = null;
        for (int i = 0; i < 80; i++) {
            HttpURLConnection connection = null;
            try {
                connection = (HttpURLConnection) url.openConnection();
                connection.setConnectTimeout(250);
                connection.setReadTimeout(250);
                if (connection.getResponseCode() == 200) {
                    return;
                }
            } catch (Exception error) {
                last = error;
            } finally {
                if (connection != null) {
                    connection.disconnect();
                }
            }
            Thread.sleep(100);
        }
        throw new Exception(last == null ? "服务没有启动" : last.getMessage());
    }

    @Override
    public void onBackPressed() {
        if (webView != null && webView.canGoBack()) {
            webView.goBack();
            return;
        }
        super.onBackPressed();
    }

    @Override
    protected void onDestroy() {
        if (server != null) {
            server.destroy();
            server = null;
        }
        if (webView != null) {
            webView.destroy();
        }
        super.onDestroy();
    }
}
