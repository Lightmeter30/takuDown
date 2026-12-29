# Draw the app's own vector mark into the Windows icon container.
function Write-AppIcon([string]$Path){
    Add-Type -AssemblyName System.Drawing
    $bmp=[Drawing.Bitmap]::new(256,256)
    $g=[Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode='AntiAlias'
    $g.ScaleTransform(6.4,6.4)
    $round=[Drawing.Drawing2D.GraphicsPath]::new()
    $round.AddArc(0,0,24,24,180,90)
    $round.AddArc(16,0,24,24,270,90)
    $round.AddArc(16,16,24,24,0,90)
    $round.AddArc(0,16,24,24,90,90)
    $round.CloseFigure()
    $brush=[Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#345df5'))
    $g.FillPath($brush,$round)
    $pen=[Drawing.Pen]::new([Drawing.ColorTranslator]::FromHtml('#8fe7ff'),4.3)
    $pen.StartCap='Round'
    $pen.EndCap='Round'
    $pen.LineJoin='Round'
    $g.DrawLines($pen,[Drawing.Point[]]@([Drawing.Point]::new(9,15),[Drawing.Point]::new(20,24),[Drawing.Point]::new(31,15)))
    $pen.Color=[Drawing.Color]::White
    $g.DrawLine($pen,20,9,20,25)
    $g.DrawLines($pen,[Drawing.Point[]]@([Drawing.Point]::new(9,22),[Drawing.Point]::new(20,31),[Drawing.Point]::new(31,22)))
    $stream=[IO.MemoryStream]::new()
    $bmp.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
    $writer=[IO.BinaryWriter]::new([IO.File]::Create($Path))
    $writer.Write([byte[]]@(0,0,1,0,1,0,0,0,0,0,1,0,32,0))
    $writer.Write([int]$stream.Length)
    $writer.Write([int]22)
    $writer.Write($stream.ToArray())
    $writer.Close()
    $stream.Dispose()
    $g.Dispose()
    $round.Dispose()
    $brush.Dispose()
    $pen.Dispose()
    $bmp.Dispose()
}
