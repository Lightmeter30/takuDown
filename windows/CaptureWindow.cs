using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Text.RegularExpressions;
using System.Windows.Forms;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

namespace TakuDown
{
internal sealed class CaptureWindow : Form
{
    readonly WebView2 web = new WebView2 { Dock = DockStyle.Fill };
    readonly TextBox address = new TextBox { Dock = DockStyle.Fill };
    readonly Button results =
        new Button { Text = "查看资源 (0)", Dock = DockStyle.Fill, FlatStyle = FlatStyle.Flat,
                     BackColor = Color.RoyalBlue, ForeColor = Color.White };
    readonly HashSet<string> seen = new HashSet<string>();
    readonly Action<object> post;
    readonly Timer scan = new Timer { Interval = 1800 };
    bool inspecting;
    static readonly Regex file =
        new Regex(@"\.(m3u8|mpd|m4s|mp4|flv|mov|avi|mkv|webm|mp3|m4a|ogg|wav|flac|aac|zip|tar|gz|7z|rar|" +
                  @"iso|pdf|epub|msi|apk|exe|torrent|jpeg|jpg|png|webp|gif|avif)$",
                  RegexOptions.IgnoreCase);
    public static bool IsWeb(string url)
    {
        Uri u;
        return Uri.TryCreate(url, UriKind.Absolute, out u) && (u.Scheme == "http" || u.Scheme == "https") &&
               u.UserInfo == "";
    }
    public CaptureWindow(CoreWebView2Environment env, string url, Action<object> callback)
    {
        post = callback;
        Text = "资源嗅探 · 在网页内播放媒体或点击下载";
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font = new Font("Microsoft YaHei UI", 10);
        ClientSize = new Size(1080, 720);
        MinimumSize = new Size(620, 460);
        StartPosition = FormStartPosition.CenterParent;
        var bar = new TableLayoutPanel { ColumnCount = 5,          RowCount = 1,
                                         Dock = DockStyle.Top,     Height = 54,
                                         Padding = new Padding(8), BackColor = Color.White };
        foreach (int w in new int[] { 64, 64, 0, 108, 158 })
            bar.ColumnStyles.Add(w == 0 ? new ColumnStyle(SizeType.Percent, 100)
                                        : new ColumnStyle(SizeType.Absolute, w));
        var back = new Button { Text = "返回", Dock = DockStyle.Fill };
        var reload = new Button { Text = "刷新", Dock = DockStyle.Fill };
        var media = new Button { Text = "解析此页", Dock = DockStyle.Fill };
        bar.Controls.Add(back);
        bar.Controls.Add(reload);
        bar.Controls.Add(address);
        bar.Controls.Add(media);
        bar.Controls.Add(results);
        Controls.Add(web);
        Controls.Add(bar);
        back.Click += (s, e) =>
        {
            if (web.CanGoBack)
                web.GoBack();
        };
        reload.Click += (s, e) => web.Reload();
        results.Click += (s, e) => Close();
        media.Click += (s, e) =>
        {
            if (web.Source != null)
                Found(web.Source.AbsoluteUri, "", 0, true, true);
            Close();
        };
        address.KeyDown += (s, e) =>
        {
            if (e.KeyCode == Keys.Enter && IsWeb(address.Text))
            {
                e.SuppressKeyPress = true;
                web.CoreWebView2.Navigate(address.Text);
            }
        };
        FormClosed += (s, e) =>
        {
            scan.Dispose();
            post(new { @event = "results" });
        };
        Shown += async (s, e) =>
        {
            try
            {
                await web.EnsureCoreWebView2Async(env);
                var core = web.CoreWebView2;
                core.Settings.AreHostObjectsAllowed = false;
                core.Settings.IsWebMessageEnabled = false;
                core.Settings.AreDevToolsEnabled = false;
                string inspector;
                using (var reader = new StreamReader(
                           typeof(CaptureWindow).Assembly.GetManifestResourceStream("inspect.js")))
                    inspector = reader.ReadToEnd();
                scan.Tick += async (o, a) =>
                {
                    if (inspecting || IsDisposed)
                        return;
                    inspecting = true;
                    try
                    {
                        var text = await core.ExecuteScriptAsync(inspector);
                        if (IsDisposed || String.IsNullOrEmpty(text) || text.Length > 4000000)
                            return;
                        var links = Native.Json().Deserialize<Dictionary<string, string>[]>(text);
                        if (links != null)
                            foreach (var link in links)
                                Found(link["url"], link["mime"], 0, false, true);
                    }
                    catch (Exception)
                    { /* The document may be replaced during the scan. */
                    }
                    finally
                    {
                        inspecting = false;
                    }
                };
                scan.Start();
                core.NavigationStarting += (o, a) => a.Cancel = !IsWeb(a.Uri);
                core.SourceChanged += (o, a) => address.Text = core.Source;
                core.PermissionRequested += (o, a) => a.State = CoreWebView2PermissionState.Deny;
                core.NewWindowRequested += (o, a) =>
                {
                    a.Handled = true;
                    if (IsWeb(a.Uri))
                        core.Navigate(a.Uri);
                };
                core.DownloadStarting += (o, a) =>
                {
                    a.Cancel = true;
                    a.Handled = true;
                    var d = a.DownloadOperation;
                    Found(d.Uri, d.MimeType, (long)(d.TotalBytesToReceive ?? 0), false, true);
                };
                core.WebResourceResponseReceived += (o, a) =>
                {
                    try
                    {
                        if (a.Request.Method != "GET" || a.Response.StatusCode < 200 ||
                            a.Response.StatusCode >= 300)
                            return;
                        var headers = a.Response.Headers;
                        string mime =
                            headers.Contains("Content-Type")
                                ? headers.GetHeader("Content-Type").Split(';') [0].ToLowerInvariant()
                                : "";
                        long length = 0;
                        if (headers.Contains("Content-Length"))
                            long.TryParse(headers.GetHeader("Content-Length"), out length);
                        if (headers.Contains("Content-Range"))
                        {
                            var range = headers.GetHeader("Content-Range").Split('/');
                            if (range.Length == 2)
                                long.TryParse(range[1], out length);
                        }
                        Found(a.Request.Uri, mime, length, false, headers.Contains("Content-Disposition"));
                    }
                    catch (System.Runtime.InteropServices.COMException)
                    {
                    }
                };
                core.Navigate(url);
            }
            catch (Exception ex)
            {
                if (!IsDisposed)
                {
                    MessageBox.Show(ex.Message);
                    Close();
                }
            }
        };
    }
    void Found(string url, string mime, long size, bool page, bool force)
    {
        if (!IsWeb(url) || url.Length > 32768 || seen.Count >= 500)
            return;
        Uri u = new Uri(url);
        if (!force && !file.IsMatch(u.AbsolutePath) &&
            !Regex.IsMatch(mime,
                           @"^(video/|audio/|image/|application/" +
                           @"(octet-stream|zip|pdf|dash\+xml|x-mpegurl|vnd.apple.mpegurl|x-bittorrent))",
                           RegexOptions.IgnoreCase))
            return;
        if (!force && mime.StartsWith("image/") && size > 0 && size < 12000)
            return;
        if (!seen.Add(url))
            return;
        string referer = web.Source == null || !IsWeb(web.Source.AbsoluteUri)
                             ? ""
                             : web.Source.GetLeftPart(UriPartial.Authority) + "/";
        post(new { @event = "capture", url, mime, size, page, referer });
        results.Text = "查看资源 (" + seen.Count + ")";
    }
}
}
