package org.takudown.app;

import android.content.*;
import android.net.Uri;
import android.provider.MediaStore;
import android.webkit.MimeTypeMap;
import java.io.*;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

final class Storage {
    static void copy(InputStream in, OutputStream out, long limit) throws IOException {
        byte[] buf = new byte[128 * 1024];
        int n;
        long total = 0;
        while ((n = in.read(buf)) != -1) {
            total += n;
            if (total > limit)
                throw new IOException("文件超过大小限制");
            out.write(buf, 0, n);
        }
    }
    static String asset(Context app, String name) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        try (InputStream in = app.getAssets().open(name)) {
            copy(in, out, 2097152);
        }
        return out.toString("UTF-8");
    }
    static synchronized void prepare(Context app, File tools) throws IOException {
        if (!new File(app.getApplicationInfo().nativeLibraryDir, "libpython.so").isFile())
            return;
        File marker = new File(tools, "version-2.ready");
        if (marker.isFile())
            return;
        tools.mkdirs();
        for (String pkg : new String[] {"python", "ffmpeg"}) {
            File root = new File(tools, pkg);
            root.mkdirs();
            java.util.Set<String> links = new java.util.HashSet<>();
            try (BufferedReader list = new BufferedReader(
                     new InputStreamReader(app.getAssets().open(pkg + ".links"), "UTF-8"))) {
                String name;
                while ((name = list.readLine()) != null) links.add(name);
            }
            try (ZipInputStream zip =
                     new ZipInputStream(new BufferedInputStream(app.getAssets().open(pkg + ".zip")))) {
                ZipEntry e;
                while ((e = zip.getNextEntry()) != null) {
                    File dest = new File(root, e.getName());
                    if (!dest.getCanonicalPath().startsWith(root.getCanonicalPath() + "/"))
                        throw new IOException("Invalid package path");
                    if (e.isDirectory()) {
                        dest.mkdirs();
                        continue;
                    }
                    dest.getParentFile().mkdirs();
                    if (links.contains(e.getName())) {
                        ByteArrayOutputStream target = new ByteArrayOutputStream();
                        copy(zip, target, 512);
                        String relative = target.toString("UTF-8");
                        if (relative.startsWith("/") || relative.contains(".."))
                            throw new IOException("Invalid library link");
                        java.nio.file.Files.deleteIfExists(dest.toPath());
                        java.nio.file.Files.createSymbolicLink(dest.toPath(), new File(relative).toPath());
                        continue;
                    }
                    try (OutputStream out = new FileOutputStream(dest)) {
                        copy(zip, out, 200_000_000);
                    }
                }
            }
        }
        try (InputStream in = app.getAssets().open("yt-dlp");
             OutputStream out = new FileOutputStream(new File(tools, "yt-dlp"))) {
            copy(in, out, 20_000_000);
        }
        marker.createNewFile();
    }
    static void export(Context app, File source, String dir) throws IOException {
        if (!source.exists())
            throw new IOException("文件已移动或删除");
        if (source.isDirectory()) {
            File[] sub = source.listFiles();
            if (sub == null)
                throw new IOException("无法访问目录");
            for (File f : sub) export(app, f, dir + "/" + source.getName());
            return;
        }
        ContentResolver resolver = app.getContentResolver();
        ContentValues v = new ContentValues();
        v.put(MediaStore.Downloads.DISPLAY_NAME, source.getName());
        v.put(MediaStore.Downloads.RELATIVE_PATH, dir);
        v.put(MediaStore.Downloads.IS_PENDING, 1);
        String ext = source.getName().substring(source.getName().lastIndexOf('.') + 1);
        String mime =
            MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext.toLowerCase(java.util.Locale.ROOT));
        v.put(MediaStore.Downloads.MIME_TYPE, mime == null ? "application/octet-stream" : mime);
        Uri uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
        if (uri == null)
            throw new IOException("无法写入系统下载目录");
        try {
            try (InputStream in = new FileInputStream(source);
                 OutputStream out = resolver.openOutputStream(uri)) {
                if (out == null)
                    throw new IOException("无法打开输出文件");
                copy(in, out, Long.MAX_VALUE);
            }
            v.clear();
            v.put(MediaStore.Downloads.IS_PENDING, 0);
            resolver.update(uri, v, null, null);
        } catch (Exception e) {
            resolver.delete(uri, null, null);
            throw e;
        }
    }
}
