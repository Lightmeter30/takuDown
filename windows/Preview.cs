#if PREVIEW
using System;
using System.Drawing;
using System.IO;
using System.Threading.Tasks;
using Microsoft.Web.WebView2.Core;
namespace TakuDown
{
internal sealed partial class MainWindow
{
    async Task Shot(string name)
    {
        await Task.Delay(600);
        using (var stream = File.Create(Path.Combine(Native.Root, name + ".png")))
            await ui.CoreWebView2.CapturePreviewAsync(CoreWebView2CapturePreviewImageFormat.Png, stream);
    }
    async void Preview()
    {
        try
        {
            await Shot("start");
            await ui.ExecuteScriptAsync("view('settings')");
            await Shot("settings");
            if (Environment.GetEnvironmentVariable("TD_CONNECTION_TEST") == "1" &&
                Path.GetFileName(Native.Root).StartsWith("smoke-", StringComparison.Ordinal))
            {
                await ui.ExecuteScriptAsync("$('chromePanel').scrollIntoView({block:'center'})");
                await Shot("chrome-connection");
                await ui.ExecuteScriptAsync("$('chromeHelp').open=true;$('chromePanel').scrollIntoView({block:'center'})");
                await Shot("chrome-help");
                await ui.ExecuteScriptAsync("view('all'); $('url').value='https://youtu.be/abcdefghijk'; resize()");
                await Shot("chrome-hint");
                File.WriteAllText(Path.Combine(Native.Root, "indicators.json"),
                                  await ui.ExecuteScriptAsync(
                                      "({youtube:$('youtubeStatus').textContent, xiaohongshu:$('xiaohongshuStatus').textContent," +
                                      "hint:$('chromeHint').hidden ? null : $('chromeHintAction').textContent})"));
                await ui.ExecuteScriptAsync("$('cookieShortcut').click(); $('youtubeImport').click()");
                await Shot("cookie-import");
                if (await ui.ExecuteScriptAsync(
                        "$('youtubeCookieStatus').textContent==='已导入 1 条' && $('xiaohongshuCookieStatus').textContent==='未导入' && " +
                        "$('chromeHintAction').textContent==='管理 Cookie' && !document.body.innerText.includes('FIXTURE_ONLY')") != "true")
                    throw new InvalidOperationException("Import state or hint did not match");
                await ui.ExecuteScriptAsync("view('all'); resize()");
                await Shot("cookie-hint");
                await ui.ExecuteScriptAsync("$('chromeHintAction').click(); $('youtubeForget').click(); $('no').click()");
                if (await ui.ExecuteScriptAsync("$('youtubeForget').hidden") != "false")
                    throw new InvalidOperationException("Cancel should keep the encrypted file");
                await ui.ExecuteScriptAsync("$('youtubeForget').click(); $('yes').click()");
                await Task.Delay(450);
                if (await ui.ExecuteScriptAsync(
                        "$('youtubeCookieStatus').textContent==='未导入' && $('youtubeForget').hidden && " +
                        "$('chromeHintAction').textContent==='管理连接'") != "true")
                    throw new InvalidOperationException("Removing imported cookies did not restore the original route");
                await ui.ExecuteScriptAsync("$('chromeHintAction').click(); $('youtubeConnect').click(); $('yes').click()");
                await Task.Delay(350);
                if (await ui.ExecuteScriptAsync("$('youtubeStatus').textContent==='未连接'&&$('chromeHintAction').textContent==='连接 Chrome'") != "true")
                    throw new InvalidOperationException("Disconnecting did not update the saved setting");
                await ui.ExecuteScriptAsync("$('url').value='';resize()");
            }
            await ui.ExecuteScriptAsync("view('capture')");
            await Shot("sniffer");
            var url = Environment.GetEnvironmentVariable("TD_TEST_URL");
            if (!String.IsNullOrEmpty(url))
            {
                await ui.ExecuteScriptAsync("view('all'); $('url').value=" + Native.Json().Serialize(url) +
                                            "; $('start').click()");
                await Task.Delay(1200);
                await Shot("tasks");
                var page = new Uri(new Uri(url), "/page").AbsoluteUri;
                await ui.ExecuteScriptAsync("browse(" + Native.Json().Serialize(page) + ")");
                await Task.Delay(3200);
                if (browser != null && !browser.IsDisposed)
                    browser.Close();
                await Shot("found");
                // Feed a local two-item catalog to the real album UI in this test build.
                await ui.ExecuteScriptAsync("catalog({type:'kuaishou',url:" + Native.Json().Serialize(url) + "})");
                await Shot("album");
                await ui.ExecuteScriptAsync("$('saveAlbum').click(); $('yes').click()");
                await Task.Delay(1200);
            }
            await ui.ExecuteScriptAsync("view('all'); theme(true)");
            await Shot("dark");
            MinimumSize = new Size(300, 500);
            ClientSize = new Size(390, 800);
            await ui.ExecuteScriptAsync("theme(false);document.documentElement.classList.add('mobile')");
            await Shot("compact");
            File.WriteAllText(Path.Combine(Native.Root, "check.json"),
                              await ui.ExecuteScriptAsync(
                                  "({width:innerWidth,scroll:document.body.scrollWidth,heading:$('title')." +
                                  "textContent, count:data.tasks.length,found:items.map(x=>x.tag)})"));
        }
        catch (Exception ex)
        {
            Native.Failure(ex);
        }
        Close();
    }
}
}
#endif
