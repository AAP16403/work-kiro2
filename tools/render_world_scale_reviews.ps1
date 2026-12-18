param(
    [string]$Renderer = 'target/debug/examples/render_enemy_review.exe',
    [string]$OutputDirectory = 'release'
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Web.Extensions
# The existing review tool projects the same triangles in PowerShell. Drawing
# them here in .NET avoids the per-triangle PowerShell overhead for whole rosters.
Add-Type -ReferencedAssemblies System.Drawing,System.Web.Extensions -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Web.Script.Serialization;
public static class ReviewDrawing {
    static int Channel(float value) {
        double c = Math.Max(0, Math.Min(1, value));
        return (int)Math.Round(255 * (c <= 0.0031308 ? 12.92*c : 1.055*Math.Pow(c, 1.0/2.4)-0.055));
    }
    public static void Draw(Graphics graphics, string json, int top) {
        var serializer = new JavaScriptSerializer();
        serializer.MaxJsonLength = Int32.MaxValue;
        // `params` is a C# keyword, so read the serialized fields as dictionaries.
        var views = serializer.DeserializeObject(json) as object[];
        using (var font = new Font("Segoe UI", 11, FontStyle.Bold, GraphicsUnit.Pixel))
        using (var text = new SolidBrush(Color.FromArgb(141,180,204)))
        using (var panel = new SolidBrush(Color.FromArgb(17,29,44)))
        using (var border = new Pen(Color.FromArgb(32,51,70))) {
            for (int i=0; i<views.Length; i++) {
                var view = (System.Collections.Generic.Dictionary<string,object>)views[i];
                var center = (object[])view["center"];
                float bx = Convert.ToSingle(center[0]), by = Convert.ToSingle(center[1]);
                int left = i*400;
                var rect = new Rectangle(left+8, top+8, 384, 304);
                graphics.FillRectangle(panel, rect);
                graphics.DrawRectangle(border, rect);
                graphics.DrawString((string)view["label"], font, text, left+20, top+16);
                float cx = left+200, cy = top+320*0.56f;
                foreach (var item in (object[])view["instances"]) {
                    var tri = (System.Collections.Generic.Dictionary<string,object>)item;
                    if (Convert.ToInt32(tri["kind"]) != 4) continue;
                    var p0 = (object[])tri["p0"]; var p1 = (object[])tri["p1"];
                    var p2 = (object[])tri["params"]; var color = (object[])tri["color"];
                    var points = new PointF[3];
                    var vertices = new object[][] {p0,p1,p2};
                    for (int j=0; j<3; j++) points[j] = new PointF(
                        cx + (Convert.ToSingle(vertices[j][0])-bx)*2,
                        cy - (Convert.ToSingle(vertices[j][1])-by)*2);
                    int a = (int)Math.Round(255*Math.Max(0,Math.Min(1,Convert.ToDouble(color[3]))));
                    using (var brush = new SolidBrush(Color.FromArgb(a,Channel(Convert.ToSingle(color[0])),Channel(Convert.ToSingle(color[1])),Channel(Convert.ToSingle(color[2])))))
                        graphics.FillPolygon(brush, points);
                }
            }
        }
    }
}
'@
$root = Split-Path -Parent $PSScriptRoot
$rendererPath = [IO.Path]::GetFullPath((Join-Path $root $Renderer))
$outputPath = [IO.Path]::GetFullPath((Join-Path $root $OutputDirectory))
if (!(Test-Path -LiteralPath $rendererPath -PathType Leaf)) { throw "Renderer missing: $rendererPath" }
[IO.Directory]::CreateDirectory($outputPath) | Out-Null

# Nominal world radii from sim/config.rs and reference radii from models3d/mod.rs.
# World rendering uses enemy_model_scale = 1.43 * visual radius / reference radius.
# The egg sac uses its nominal 16-unit radius; its pulse varies in play.
$regular = @(
    @('player', 1.34),
    @('chaser', (1.43 * 13.65 / 22)), @('bomber', (1.43 * 13.65 / 17)),
    @('ranged', (1.43 * 13.65 / 20)), @('sniper', (1.43 * 13.65 / 27)),
    @('tank', (1.43 * 17.5 / 28)), @('charger', (1.43 * 17 / 26.6)),
    @('spitter', (1.43 * 13.65 / 32)), @('flyer', (1.43 * 13.86 / 21.3)),
    @('engineer', (1.43 * 14.7 / 22)), @('swarm', (1.43 * 12.3 / 15.3)),
    @('egg_sac', (1.43 * 16 / 14))
)
# World rendering uses BOSS_RADIUS * 1.05 for most bosses, and applies
# boss_model_scale = visual radius / 34 * 1.08 (1.0 for Storm Sovereign).
$bosses = @(
    @('boss_thunder', (33.6 * 1.05 / 34)),
    @('boss_laser', (33.6 * 1.05 / 34 * 1.08)),
    @('boss_trapmaster', (33.6 * 1.05 / 34 * 1.08)),
    @('boss_swarmqueen', (33.6 * 1.05 / 34 * 1.08)),
    @('boss_brute', (33.6 * 1.05 / 34 * 1.08)),
    @('boss_abyss_gaze', (33.6 * 1.05 / 34 * 1.08)),
    @('boss_womb_core', (33.6 * 1.05 / 34 * 1.08)),
    @('boss_eclipse_archon', (33.6 * 1.05 / 34 * 1.08))
)

$temporary = Join-Path ([IO.Path]::GetTempPath()) ('plouto-review-' + [Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($temporary) | Out-Null
try {
    foreach ($group in @(@('regular', $regular), @('boss', $bosses))) {
        $models = $group[1]
        # Match the existing review tool's 400x320 cards and 2x display zoom.
        $cardWidth = 400
        $cardHeight = 320
        $header = 28
        $sheet = [System.Drawing.Bitmap]::new($cardWidth * 8, ($cardHeight + $header) * $models.Count)
        $graphics = [System.Drawing.Graphics]::FromImage($sheet)
        $font = [System.Drawing.Font]::new('Segoe UI', 15, [System.Drawing.FontStyle]::Bold)
        $brush = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(141, 180, 204))
        try {
            $graphics.Clear([System.Drawing.Color]::FromArgb(13, 21, 34))
            for ($row = 0; $row -lt $models.Count; $row++) {
                $model = $models[$row][0]
                $scale = ([double]$models[$row][1]).ToString('R', [Globalization.CultureInfo]::InvariantCulture)
                $json = Join-Path $temporary 'views.json'
                & $rendererPath $model $json $scale
                if ($LASTEXITCODE -ne 0) { throw "Renderer failed for $model" }
                $top = $row * ($cardHeight + $header)
                $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
                $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                $graphics.DrawString("$model  |  model scale $scale", $font, $brush, 12, $top)
                [ReviewDrawing]::Draw($graphics, [IO.File]::ReadAllText($json), $top + $header)
                Remove-Item -LiteralPath $json
            }
            $destinationFile = Join-Path $outputPath ("character_render_{0}_world_scale_review.png" -f $group[0])
            $sheet.Save($destinationFile, [System.Drawing.Imaging.ImageFormat]::Png)
            Write-Output $destinationFile
        } finally {
            $brush.Dispose(); $font.Dispose(); $graphics.Dispose(); $sheet.Dispose()
        }
    }
} finally {
    $file = Join-Path $temporary 'views.json'
    if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    Remove-Item -LiteralPath $temporary
}
