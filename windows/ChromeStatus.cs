using System;
using System.Globalization;
using System.IO;
using System.Text;
using Map = System.Collections.Generic.Dictionary<string, object>;

namespace TakuDown
{
// Only a manually captured summary. The app never connects to Chrome.
internal static class ChromeStatus
{
    static string FilePath
    {
        get { return Path.Combine(Native.Root, "chrome-login-status.json"); }
    }

    public static void Clear()
    {
        File.Delete(FilePath);
    }

    public static object Read()
    {
        var file = new FileInfo(FilePath);
        if (!file.Exists)
            return null;
        const string error = "无法读取 Chrome 登录状态记录，请重新检查。";
        if (file.Length > 2048 || (file.Attributes & FileAttributes.ReparsePoint) != 0)
            throw new InvalidDataException(error);
        Map data;
        try
        {
            var json = Native.Json();
            json.MaxJsonLength = 2048;
            json.RecursionLimit = 3;
            data = json.Deserialize<Map>(File.ReadAllText(file.FullName, Encoding.UTF8));
        }
        catch (ArgumentException)
        {
            throw new InvalidDataException(error);
        }
        object version, timestamp, youtube, xhs;
        DateTime checkedAt;
        if (data == null || data.Count != 4 ||
            !data.TryGetValue("version", out version) || !object.Equals(version, 1) ||
            !data.TryGetValue("checkedAtUtc", out timestamp) ||
            !DateTime.TryParseExact(timestamp as string, "yyyy-MM-dd'T'HH:mm:ss'Z'",
                                    CultureInfo.InvariantCulture,
                                    DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal,
                                    out checkedAt) ||
            !data.TryGetValue("youtube", out youtube) || !Valid(youtube as string) ||
            !data.TryGetValue("xiaohongshu", out xhs) || !Valid(xhs as string))
            throw new InvalidDataException(error);
        return new {
            checkedAt = checkedAt.ToLocalTime().ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture),
            youtube = (string)youtube,
            xiaohongshu = (string)xhs
        };
    }

    static bool Valid(string value)
    {
        return value == "signed_in" || value == "signed_out" || value == "unknown";
    }
}
}
