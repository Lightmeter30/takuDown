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
            if (Environment.GetEnvironmentVariable("TD_STATUS_TEST") == "1" &&
                Path.GetFileName(Native.Root).StartsWith("smoke-", StringComparison.Ordinal))
            {
                await ui.ExecuteScriptAsync("$('chromeStatus').scrollIntoView({block:'center'})");
                await Shot("chrome-status");
                File.WriteAllText(Path.Combine(Native.Root, "indicators.json"),
                                  await ui.ExecuteScriptAsync(
                                      "({visible:!$('chromeStatus').hidden, youtube:$('youtubeStatus').textContent," +
                                      "xiaohongshu:$('rednoteStatus').textContent})"));
                await ui.ExecuteScriptAsync("$('forgetChrome').click(); $('yes').click()");
                await Task.Delay(350);
                if (await ui.ExecuteScriptAsync("$('chromeStatus').hidden") != "true")
                    throw new InvalidOperationException("Clearing the test profile did not hide its status");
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
