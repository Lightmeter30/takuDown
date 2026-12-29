using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;
using Map = System.Collections.Generic.Dictionary<string, object>;

namespace TakuDown
{
internal static class Native
{
    [DllImport("takudown.dll", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr td_request(byte[] text);
    [DllImport("takudown.dll", CallingConvention = CallingConvention.Cdecl)]
    private static extern void td_free(IntPtr text);

    public static JavaScriptSerializer Json()
    {
        return new JavaScriptSerializer { MaxJsonLength = 16 * 1024 * 1024 };
    }
    public static object Call(object request)
    {
        var input = Encoding.UTF8.GetBytes(Json().Serialize(request) + "\0");
        IntPtr ptr = td_request(input);
        if (ptr == IntPtr.Zero)
            throw new Exception("下载引擎无响应");
        try
        {
            int len = 0;
            while (Marshal.ReadByte(ptr, len) != 0)
                len++;
            byte[] result = new byte[len];
            Marshal.Copy(ptr, result, 0, len);
            var data = Json().Deserialize<Map>(Encoding.UTF8.GetString(result));
            if (!(bool)data["ok"])
                throw new Exception((string)data["error"]);
            return data["result"];
        }
        finally
        {
            td_free(ptr);
        }
    }
    public static string Root =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "takuDown");
    public static string Tools = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "tools");
    public static string DownloadDir = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads", "takuDown");
    [DllImport("user32.dll")]
    static extern bool SetProcessDpiAwarenessContext(IntPtr context);
    [STAThread]
    public static void Main()
    {
        try
        {
            SetProcessDpiAwarenessContext(new IntPtr(-4));
        }
        catch (EntryPointNotFoundException)
        {
        }
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
#if PREVIEW
        Root = Path.GetFullPath(Environment.GetEnvironmentVariable("TD_PREVIEW_DIR"));
        DownloadDir = Path.Combine(Root, "Downloads");
        Tools = Environment.GetEnvironmentVariable("TD_TOOLS") ?? Tools;
#endif
        bool first;
        using (var single = new Mutex(true, @"Local\takuDown-" + Root.GetHashCode(), out first))
        {
            if (!first)
            {
                MessageBox.Show("takuDown 已在运行。");
                return;
            }
            try
            {
                Directory.CreateDirectory(Root);
                Directory.CreateDirectory(DownloadDir);
                foreach (string file in Directory.GetFiles(Root, "session-*.txt"))
                    File.Delete(file);
                Call(new { action = "init", state = Root, output = DownloadDir, tools = Tools });
                Application.Run(new MainWindow());
            }
            catch (Exception ex)
            {
                Failure(ex);
            }
        }
    }
    public static void Failure(Exception ex)
    {
#if PREVIEW
        File.WriteAllText(Path.Combine(Root, "failure.txt"), ex.ToString());
#else
        MessageBox.Show(ex.Message + "\n请检查 WebView2 运行时和应用文件是否完整。", "takuDown",
                        MessageBoxButtons.OK, MessageBoxIcon.Error);
#endif
    }
}

internal sealed partial class MainWindow : Form
{
    readonly WebView2 ui = new WebView2 { Dock = DockStyle.Fill };
    readonly string prefFile = Path.Combine(Native.Root, "preferences.json");
    readonly Map prefs = new Map();
    CaptureWindow browser;
    CoreWebView2Environment environment;
    bool closing;
    public MainWindow()
    {
        Text = "takuDown";
        BackColor = Color.FromArgb(247, 249, 253);
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(1120, 740);
        MinimumSize = new Size(820, 580);
        Controls.Add(ui);
        Shown += Initialize;
        FormClosing += Shutdown;
    }
    async void Initialize(object sender, EventArgs args)
    {
        try
        {
            if (File.Exists(prefFile))
            {
                foreach (var pair in Native.Json().Deserialize<Map>(File.ReadAllText(prefFile)))
                    prefs[pair.Key] = pair.Value;
            }
            environment =
                await CoreWebView2Environment.CreateAsync(null, Path.Combine(Native.Root, "WebView2"));
            await ui.EnsureCoreWebView2Async(environment);
            var core = ui.CoreWebView2;
            core.Settings.AreDevToolsEnabled = false;
            core.Settings.AreDefaultContextMenusEnabled = false;
            core.Settings.IsStatusBarEnabled = false;
            core.Settings.IsZoomControlEnabled = false;
            core.Settings.AreHostObjectsAllowed = false;
#if PREVIEW
            core.NavigationStarting += (s, e) =>
                File.AppendAllText(Path.Combine(Native.Root, "events.txt"),
                                   "nav " + e.Uri.Substring(0, Math.Min(e.Uri.Length, 72)) + "\n");
            core.NavigationCompleted += async (s, e) =>
            {
                await Task.Delay(900);
                File.AppendAllText(
                    Path.Combine(Native.Root, "events.txt"),
                    "loaded " + e.IsSuccess + " " + e.WebErrorStatus + " " +
                        await ui.ExecuteScriptAsync(
                            "({url:location.href.slice(0,60),len:document.body.innerText.length,api:typeof " +
                            "send,toast:document.getElementById('toast')?.textContent})") +
                        "\n");
            };
            core.WebMessageReceived += (s, e) =>
                File.AppendAllText(Path.Combine(Native.Root, "events.txt"), "msg " + e.Source + "\n");
#endif
            bool booting = true;
            core.NavigationStarting += (s, e) =>
            {
                e.Cancel =
                    !booting || !e.Uri.StartsWith("data:text/html", StringComparison.OrdinalIgnoreCase);
                booting = false;
            };
            core.NewWindowRequested += (s, e) => e.Handled = true;
            core.DownloadStarting += (s, e) => e.Cancel = true;
            core.WebMessageReceived += Receive;
            using (var reader = new StreamReader(
                       typeof(MainWindow).Assembly.GetManifestResourceStream("ui.html"), Encoding.UTF8))
                core.NavigateToString(reader.ReadToEnd());
        }
        catch (Exception ex)
        {
            Native.Failure(ex);
            Close();
        }
    }
    void Post(object value)
    {
        if (!closing && !IsDisposed && ui.CoreWebView2 != null)
            ui.CoreWebView2.PostWebMessageAsJson(Native.Json().Serialize(value));
    }
    async void Receive(object sender, CoreWebView2WebMessageReceivedEventArgs args)
    {
        if (args.Source != "about:blank" || closing)
            return;
        object seq = null;
        try
        {
            Map msg = Native.Json().Deserialize<Map>(args.WebMessageAsJson);
            seq = msg["seq"];
            object result = await HandleCommand(msg);
            Post(new { seq, ok = true, result });
        }
        catch (Exception ex)
        {
            Post(new { seq, ok = false, error = ex.Message });
        }
    }
    async Task<object> HandleCommand(Map msg)
    {
        string action = (string)msg["action"];
        switch (action)
        {
        case "catalog":
#if PREVIEW
            if ((string)msg["type"] == "kuaishou" && (string)msg["url"] == Environment.GetEnvironmentVariable("TD_TEST_URL"))
            {
                var origin = new Uri((string)msg["url"]);
                return new { title = "测试图集", items = new[] {
                    new { name = "one.svg", url = new Uri(origin, "/poster").AbsoluteUri },
                    new { name = "two.svg", url = new Uri(origin, "/poster2").AbsoluteUri }
                }};
            }
#endif
            if ((string)msg["type"] == "quark")
            {
                var auth = await ui.CoreWebView2.CookieManager.GetCookiesAsync(
                    "https://drive-pc.quark.cn/1/clouddrive/file/sort");
                msg["cookie"] = String.Join("; ", auth.Select(c => c.Name + "=" + c.Value));
                msg["agent"] = ui.CoreWebView2.Settings.UserAgent;
            }
            return await Task.Run(() => Native.Call(msg));
        case "preferences":
            return prefs;
        case "cookieVault":
        {
            // The renderer never selects a path and never sees the file's contents.
            string op = (string)msg["op"];
            if (op == "get")
                return await Task.Run(() => Native.Call(new { action, op }));
            string site = (string)msg["site"];
            if (site != "youtube" && site != "xiaohongshu")
                throw new Exception("不支持这个网站");
            if (op == "remove")
                return await Task.Run(() => Native.Call(new { action, op, site }));
            if (op != "import")
                throw new Exception("未知的 Cookie 操作");
            string nativePath;
#if PREVIEW
            if (Environment.GetEnvironmentVariable("TD_CONNECTION_TEST") == "1" &&
                Path.GetFileName(Native.Root).StartsWith("smoke-", StringComparison.Ordinal))
                nativePath = Path.Combine(Native.Root, "synthetic.txt");
            else
#endif
            using (var dlg = new OpenFileDialog {
                Title = "导入 " + (site == "youtube" ? "YouTube" : "小红书") + " Cookie",
                Filter = "Cookie 导出文件|*.txt;*.json;*.cookies|所有文件|*.*",
                RestoreDirectory = true, CheckFileExists = true, Multiselect = false
            })
            {
                if (dlg.ShowDialog(this) != DialogResult.OK)
                    return null;
                nativePath = dlg.FileName;
            }
            return await Task.Run(() => Native.Call(new { action, op, site, nativePath }));
        }
        case "chrome":
            // Chrome interaction must stay off the WinForms message loop.
            return await Task.Run(() => Native.Call(msg));
        case "preference":
            prefs[(string)msg["key"]] = msg["value"];
            File.WriteAllText(prefFile, Native.Json().Serialize(prefs));
            return true;
        case "ready":
#if PREVIEW
            BeginInvoke(new Action(Preview));
#endif
            return true;
        case "paste":
            return Clipboard.GetText();
        case "copy":
            Clipboard.SetText((string)msg["text"]);
            return true;
        case "torrent":
            using (var dlg =
                       new OpenFileDialog { Filter = "BitTorrent 种子|*.torrent", CheckFileExists = true })
            {
                if (dlg.ShowDialog(this) != DialogResult.OK)
                    return false;
                return Native.Call(new { action = "localTorrent", path = dlg.FileName,
                                         name = Path.GetFileNameWithoutExtension(dlg.FileName) });
            }
        case "choose":
            using (var dlg =
                       new FolderBrowserDialog { Description = "选择下载位置", ShowNewFolderButton = true })
            {
                if (dlg.ShowDialog(this) != DialogResult.OK)
                    return false;
                return Native.Call(new { action = "settings", folder = dlg.SelectedPath });
            }
        case "folder":
            string root = (string)((Map)Native.Call(new { action = "list" }))["output"];
            Directory.CreateDirectory(root);
            Process.Start("explorer.exe", "\"" + root + "\"");
            return true;
        case "reveal":
            string path = (string)Native.Call(msg);
            if (!File.Exists(path) && !Directory.Exists(path))
                throw new Exception("文件已移动或删除");
            Process.Start("explorer.exe", "/select,\"" + path + "\"");
            return true;
        case "browse":
            var url = (string)msg["url"];
            if (!CaptureWindow.IsWeb(url))
                throw new Exception("无效的网页地址");
            if (browser != null && !browser.IsDisposed)
                browser.Close();
            browser = new CaptureWindow(environment, url, Post);
            browser.Show(this);
            return true;
        case "wipe":
            if (browser != null && !browser.IsDisposed)
                browser.Close();
            Native.Call(new { action = "disconnect", forgetSessions = true });
            await ui.CoreWebView2.Profile.ClearBrowsingDataAsync();
            return true;
        case "add":
            if (msg.ContainsKey("session"))
            {
                msg["agent"] = ui.CoreWebView2.Settings.UserAgent;
                if ((bool)msg["session"] && CaptureWindow.IsWeb((string)msg["url"]))
                {
                    var cookies = await ui.CoreWebView2.CookieManager.GetCookiesAsync((string)msg["url"]);
                    msg["cookie"] = String.Join("; ", cookies.Select(c => c.Name + "=" + c.Value));
                }
            }
            break;
        }
        return Native.Call(msg);
    }
    async void Shutdown(object sender, FormClosingEventArgs e)
    {
        if (closing)
            return;
        e.Cancel = true;
        closing = true;
        try
        {
            Native.Call(new { action = "pauseAll" });
            for (int i = 0; i < 60; i++)
            {
                if (Convert.ToInt32(((Map)Native.Call(new { action = "list" }))["active"]) == 0)
                    break;
                await Task.Delay(80);
            }
        }
        finally
        {
            BeginInvoke(new Action(Close));
        }
    }
}
}
