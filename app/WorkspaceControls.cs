using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace MeetingNotula {
    public partial class MainForm {
        static readonly Color Ink = Color.FromArgb(33, 32, 30);
        static readonly Color Surface = Color.FromArgb(45, 43, 40);
        static readonly Color Line = Color.FromArgb(78, 74, 69);
        static readonly Color TextInk = Color.FromArgb(249, 246, 239);
        static readonly Color Muted = Color.FromArgb(200, 192, 181);
        static readonly Color Accent = Color.FromArgb(151, 221, 196);
        static readonly Color Tint = Color.FromArgb(50, 70, 61);
        static readonly Color Rail = Color.FromArgb(26, 25, 24);
        static readonly Color RailText = Color.FromArgb(221, 214, 204);
        static readonly Color RailHover = Color.FromArgb(48, 46, 43);
        static readonly Color RailSelected = Color.FromArgb(59, 56, 52);
        static readonly Color ErrorInk = Color.FromArgb(255, 164, 151);
        static readonly Font GlyphFont = new Font("Segoe MDL2 Assets", 13F);
        readonly ToolTip actionTips = new ToolTip { InitialDelay = 350, ReshowDelay = 100, ShowAlways = true };

        static void DrawIcon(Graphics graphics, string glyph, Rectangle rect, Color color) {
            if (glyph == "folder") {
                int size = GlyphFont.Height;
                float x = rect.Left + (rect.Width - size) / 2F;
                float y = rect.Top + (rect.Height - size) / 2F;
                float unit = size / 22F;
                using (var pen = new Pen(color, 1.4F * unit)) {
                    pen.LineJoin = LineJoin.Round;
                    graphics.DrawPolygon(pen, new[] {
                        new PointF(x + 2 * unit, y + 18 * unit), new PointF(x + 2 * unit, y + 5 * unit),
                        new PointF(x + 8 * unit, y + 5 * unit), new PointF(x + 10 * unit, y + 7 * unit),
                        new PointF(x + 18 * unit, y + 7 * unit), new PointF(x + 18 * unit, y + 10 * unit),
                        new PointF(x + 21 * unit, y + 10 * unit), new PointF(x + 18 * unit, y + 18 * unit)
                    });
                    graphics.DrawLines(pen, new[] { new PointF(x + 2 * unit, y + 18 * unit),
                        new PointF(x + 5 * unit, y + 10 * unit), new PointF(x + 18 * unit, y + 10 * unit) });
                }
                return;
            }
            TextRenderer.DrawText(graphics, glyph, GlyphFont, rect, color,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
        }

        sealed class StudioButton : Button {
            public string Glyph = "";
            public bool IconOnly, Primary, Navigation, OnRail, Destructive, Tinted;
            bool hovered;
            bool selected;

            public bool Selected {
                get { return selected; }
                set {
                    if (selected == value) return;
                    selected = value;
                    AccessibleDescription = value ? "Geselecteerd" : "";
                    Invalidate();
                }
            }

            protected override void OnMouseEnter(EventArgs e) {
                base.OnMouseEnter(e);
                hovered = true;
                Invalidate();
            }

            protected override void OnMouseLeave(EventArgs e) {
                base.OnMouseLeave(e);
                hovered = false;
                Invalidate();
            }

            protected override void OnPaint(PaintEventArgs e) {
                Color background = Parent == null ? Surface : Parent.BackColor;
                Color fill = background;
                Color foreground = OnRail ? RailText : TextInk;
                if (Enabled && Primary) {
                    fill = Destructive
                        ? (hovered ? Color.FromArgb(255, 186, 176) : ErrorInk)
                        : (hovered ? Color.FromArgb(183, 238, 219) : Accent);
                    foreground = Rail;
                } else if (OnRail) {
                    fill = selected ? RailSelected : hovered ? RailHover : background;
                    if (selected) foreground = TextInk;
                } else if (Enabled && (selected || hovered || Tinted)) {
                    fill = Tinted ? (hovered ? RailSelected : Surface) : Tint;
                    foreground = Tinted ? TextInk : Accent;
                } else if (!Enabled) {
                    fill = Primary ? Ink : background;
                    foreground = Color.FromArgb(156, 148, 138);
                }

                e.Graphics.Clear(background);
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                int diameter = Math.Min(12, Math.Min(Width - 1, Height - 1));
                if (diameter < 2) return;
                using (var shape = new GraphicsPath()) {
                    shape.AddArc(0, 0, diameter, diameter, 180, 90);
                    shape.AddArc(Width - 1 - diameter, 0, diameter, diameter, 270, 90);
                    shape.AddArc(Width - 1 - diameter, Height - 1 - diameter, diameter, diameter, 0, 90);
                    shape.AddArc(0, Height - 1 - diameter, diameter, diameter, 90, 90);
                    shape.CloseFigure();
                    using (var brush = new SolidBrush(fill)) e.Graphics.FillPath(brush, shape);
                    if (Tinted && Enabled)
                        using (var pen = new Pen(Line)) e.Graphics.DrawPath(pen, shape);
                }
                if (OnRail && selected)
                    using (var brush = new SolidBrush(Accent)) e.Graphics.FillRectangle(brush, 0, 10, 2, Height - 20);
                if (IconOnly) {
                    DrawIcon(e.Graphics, Glyph, ClientRectangle, foreground);
                } else {
                    int iconWidth = Glyph.Length == 0 ? 0 : Font.Height + 9;
                    int textWidth = TextRenderer.MeasureText(e.Graphics, Text, Font, Size.Empty, TextFormatFlags.NoPadding).Width;
                    int left = Navigation ? 12 : Math.Max(8, (Width - iconWidth - textWidth) / 2);
                    if (iconWidth > 0) DrawIcon(e.Graphics, Glyph, new Rectangle(left, 0, iconWidth - 7, Height), foreground);
                    TextRenderer.DrawText(e.Graphics, Text, Font,
                        new Rectangle(left + iconWidth, 0, Math.Max(1, Width - left - iconWidth - 8), Height),
                        foreground, TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPadding);
                }
                if (Focused && ShowFocusCues) {
                    using (var pen = new Pen(Primary && Enabled ? Rail : Accent))
                        e.Graphics.DrawRectangle(pen, 3, 3, Width - 7, Height - 7);
                }
            }
        }

        sealed class StudioPicker : ComboBox {
            public StudioPicker() {
                SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
                SelectedIndexChanged += (s, e) => Invalidate();
                EnabledChanged += (s, e) => Invalidate();
                DropDown += (s, e) => Invalidate();
                DropDownClosed += (s, e) => Invalidate();
            }

            protected override void OnPaint(PaintEventArgs e) {
                base.OnPaint(e);
                e.Graphics.Clear(BackColor);
                var foreground = Enabled ? TextInk : Muted;
                string text = SelectedItem == null ? "Geen keuze beschikbaar" : SelectedItem.ToString();
                var textBounds = new Rectangle(8, 0, Math.Max(1, Width - 38), Height);
                TextRenderer.DrawText(e.Graphics, text, Font, textBounds, foreground,
                    TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPadding);
                DrawIcon(e.Graphics, DroppedDown ? "\uE70E" : "\uE70D",
                    new Rectangle(Width - 28, 0, 24, Height), foreground);
            }
        }

        void ConfigureButton(Button button, string text, EventHandler click, bool primary = false,
                             string glyph = "", bool iconOnly = false) {
            var studio = (StudioButton)button;
            studio.Text = text;
            studio.AccessibleName = text;
            studio.Glyph = glyph;
            studio.IconOnly = iconOnly;
            studio.Primary = primary;
            studio.Height = 40;
            studio.Margin = new Padding(0, 0, 8, 0);
            studio.FlatStyle = FlatStyle.Flat;
            studio.FlatAppearance.BorderSize = 0;
            studio.Cursor = Cursors.Hand;
            studio.Font = new Font("Segoe UI Semibold", 10F);
            studio.Click += click;
            actionTips.SetToolTip(studio, text);
        }

        Button IconAction(string label, string glyph, EventHandler click) {
            var button = new StudioButton { Width = 42 };
            ConfigureButton(button, label, click, false, glyph, true);
            return button;
        }

        static Control IconTile(string glyph, Color background, Color foreground) {
            var icon = new Panel { Dock = DockStyle.Fill, Margin = Padding.Empty, BackColor = background };
            icon.Paint += (s, e) => DrawIcon(e.Graphics, glyph, icon.ClientRectangle, foreground);
            return icon;
        }

        static Label Copy(string text, int size = 10, bool strong = false) {
            return new Label {
                Text = text, Dock = DockStyle.Fill, Margin = Padding.Empty,
                ForeColor = strong ? TextInk : Muted, AutoEllipsis = true,
                TextAlign = ContentAlignment.MiddleLeft,
                Font = new Font(strong ? "Segoe UI Semibold" : "Segoe UI", size)
            };
        }

        static void Outline(Control surface) {
            surface.Paint += (s, e) => {
                using (var pen = new Pen(Line))
                    e.Graphics.DrawRectangle(pen, 0, 0, surface.Width - 1, surface.Height - 1);
            };
        }
    }
}
