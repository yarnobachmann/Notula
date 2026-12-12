using System;
using System.Collections;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Text;
using System.Windows.Forms;
using Row = System.Collections.Generic.Dictionary<string, object>;

namespace MeetingNotula {
    public partial class MainForm : Form {
        Label status = new Label();
        Panel statusIndicator = new Panel();
        Label elapsed = new Label();
        Label info = new Label();
        TextBox title = new TextBox();
        TextBox meetingLink = new TextBox();
        RichTextBox transcript = new RichTextBox();
        RichTextBox notesBox = new RichTextBox();
        RichTextBox notesPreview;
        Label transcriptPlaceholder, notesPlaceholder;
        readonly StudioButton transcriptImport = new StudioButton();
        StudioButton editNotes;
        bool editingNotes;
        Button start = new StudioButton(), stop = new StudioButton(), save = new StudioButton(), refreshAudio = new StudioButton();
        Button importFiles = new StudioButton();
        ComboBox modelPicker = new StudioPicker(), microphonePicker = new StudioPicker(), outputPicker = new StudioPicker();
        ComboBox languagePicker = new StudioPicker();
        CheckBox keepAudio = new CheckBox();
        WasapiCapture capture;
        string sessionDir;
        DateTime started;
        Process worker;
        readonly Timer clockTimer = new Timer();
        bool workerListReceived;
        bool finalizing;
        readonly object workerLock = new object();
        readonly object tracksLock = new object();
        readonly System.Collections.Generic.List<System.Collections.Generic.Dictionary<string,object>> tracks = new System.Collections.Generic.List<System.Collections.Generic.Dictionary<string,object>>();
        System.Collections.Generic.List<System.Collections.Generic.Dictionary<string,object>> finalSegments = new System.Collections.Generic.List<System.Collections.Generic.Dictionary<string,object>>();
        System.Collections.Generic.Dictionary<string,object> finalMinutes;

        public MainForm() {
            Text = "Notula";
            FormBorderStyle = FormBorderStyle.None;
            Padding = new Padding(1);
            ClientSize = new Size(1140, 700);
            MinimumSize = new Size(900, 640);
            StartPosition = FormStartPosition.CenterScreen;
            AutoScaleMode = AutoScaleMode.Dpi;
            Font = new Font("Segoe UI", 10F);
            BackColor = Line;
            ForeColor = TextInk;
            Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);

            var shell = Grid(2, 3);
            shell.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 182));
            shell.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            shell.RowStyles.Add(new RowStyle(SizeType.Absolute, 56));
            shell.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            shell.RowStyles.Add(new RowStyle(SizeType.Absolute, 80));
            var titleBar = BuildTitleBar();
            shell.Controls.Add(titleBar, 0, 0);
            shell.SetColumnSpan(titleBar, 2);

            var navigation = BuildNavigation();
            shell.Controls.Add(navigation, 0, 1);
            shell.SetRowSpan(navigation, 2);
            shell.Controls.Add(BuildWorkspace(), 1, 1);
            shell.Controls.Add(BuildTransport(), 1, 2);

            statusIndicator.Dock = DockStyle.Fill;
            statusIndicator.Margin = Padding.Empty;
            statusIndicator.Paint += (s, e) => {
                using (var brush = new SolidBrush(status.ForeColor))
                    e.Graphics.FillEllipse(brush, 0, Math.Max(0, (statusIndicator.Height - 7) / 2), 7, 7);
            };
            status.Text = "Lokale modellen zoeken";
            status.ForeColor = Muted;
            status.Dock = DockStyle.Fill;
            status.BackColor = Surface;
            status.Margin = Padding.Empty;
            status.Font = new Font("Segoe UI", 9F);
            status.TextAlign = ContentAlignment.MiddleLeft;
            status.AutoEllipsis = true;
            elapsed.Text = "00:00:00";
            elapsed.Dock = DockStyle.Fill;
            elapsed.BackColor = Surface;
            elapsed.TextAlign = ContentAlignment.MiddleCenter;
            elapsed.Font = new Font("Consolas", 15F);
            elapsed.ForeColor = TextInk;
            elapsed.AccessibleName = "Opnameduur";
            Controls.Add(shell);
            languagePicker.Items.AddRange(new object[] { "Nederlands", "Engels", "Automatisch", "Vertaal naar Engels" });
            languagePicker.SelectedIndex = 0;

            meterTimer.Tick += (s, e) => {
                micLevel = capture == null ? 0 : Math.Max(micLevel * .73f, capture.MicrophonePeak);
                outputLevel = capture == null ? 0 : Math.Max(outputLevel * .73f, capture.OutputPeak);
                micMeter.Invalidate();
                outputMeter.Invalidate();
            };
            clockTimer.Interval = 1000;
            clockTimer.Tick += (s, e) => {
                var duration = DateTime.Now - started;
                elapsed.Text = String.Format("{0:00}:{1:00}:{2:00}", (int)duration.TotalHours, duration.Minutes, duration.Seconds);
            };
            Shown += (s, e) => LoadEndpoints();
            FormClosing += (s, e) => {
                if (capture == null && !finalizing && !installing) return;
                e.Cancel = true;
                MessageBox.Show(this, "Rond de actieve opname of verwerking af voordat je Notula sluit.", "Notula");
            };
            Disposed += (s, e) => {
                meterTimer.Dispose();
                clockTimer.Dispose();
                actionTips.Dispose();
            };
            FormClosed += (s, e) => {
                meterTimer.Stop();
                clockTimer.Stop();
                try { SendWorker("{\"type\":\"quit\"}"); } catch (IOException) { }
            };
        }

        static TableLayoutPanel Grid(int columns, int rows) {
            var grid = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = columns, RowCount = rows,
                Margin = Padding.Empty, ForeColor = TextInk };
            if (columns == 1) grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            if (rows == 1) grid.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            return grid;
        }

        Control BuildTitleBar() {
            var bar = Grid(5, 1);
            bar.BackColor = Rail;
            bar.Padding = new Padding(16, 8, 8, 8);
            bar.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 36));
            bar.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            for (int i = 0; i < 3; i++) bar.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 40));
            var mark = new Panel { Dock = DockStyle.Fill, BackColor = Tint, Margin = new Padding(0, 2, 0, 2) };
            mark.Paint += (s, e) => {
                int[] heights = { 7, 13, 19, 13, 7 };
                int x = mark.Width / 2 - 9;
                using (var pen = new Pen(Accent, 2)) {
                    pen.StartCap = pen.EndCap = System.Drawing.Drawing2D.LineCap.Round;
                    for (int i = 0; i < heights.Length; i++) {
                        int y = (mark.Height - heights[i]) / 2;
                        e.Graphics.DrawLine(pen, x + 4 * i, y, x + 4 * i, y + heights[i]);
                    }
                }
            };
            var brand = Copy("Notula", 16, true);
            brand.Padding = new Padding(11, 0, 0, 0);
            bar.Controls.Add(mark, 0, 0);
            bar.Controls.Add(brand, 1, 0);
            bar.Controls.Add(WindowButton("\uE921", "Minimaliseren", (s, e) => WindowState = FormWindowState.Minimized), 2, 0);
            var maximize = (StudioButton)WindowButton("\uE922", "Maximaliseren of herstellen", (s, e) => ToggleMaximize());
            Resize += (s, e) => {
                maximize.Glyph = WindowState == FormWindowState.Maximized ? "\uE923" : "\uE922";
                maximize.Invalidate();
            };
            bar.Controls.Add(maximize, 3, 0);
            bar.Controls.Add(WindowButton("\uE8BB", "Sluiten", (s, e) => Close()), 4, 0);
            foreach (Control surface in new Control[] { bar, mark, brand }) {
                surface.MouseDown += (s, e) => {
                    if (e.Button != MouseButtons.Left || e.Clicks > 1 || WindowState == FormWindowState.Maximized) return;
                    ReleaseCapture();
                    SendMessage(Handle, 0xA1, (IntPtr)2, IntPtr.Zero);
                };
                surface.DoubleClick += (s, e) => ToggleMaximize();
            }
            return bar;
        }

        static void PaintMeter(Panel meter, Graphics graphics, float peak) {
            int segments = Math.Max(8, Math.Min(28, meter.Width / 7));
            int height = Math.Min(8, meter.Height);
            int y = (meter.Height - height) / 2;
            int lit = peak <= 0 ? 0 : Math.Max(0, Math.Min(segments,
                (int)Math.Ceiling((60 + 20 * Math.Log10(peak)) * segments / 60)));
            using (var idle = new SolidBrush(Line))
            using (var live = new SolidBrush(Accent))
            using (var high = new SolidBrush(Color.FromArgb(235, 182, 122))) {
                for (int i = 0; i < segments; i++) {
                    int x = i * meter.Width / segments;
                    int width = Math.Max(1, (i + 1) * meter.Width / segments - x - 2);
                    graphics.FillRectangle(i >= lit ? idle : i >= segments - 3 ? high : live, x, y, width, height);
                }
            }
        }

        readonly Panel pageHost = new Panel { Dock = DockStyle.Fill, Margin = Padding.Empty };
        Control[] pages;
        StudioButton[] pageButtons;

        Control BuildNavigation() {
            var rail = Grid(1, 6);
            rail.BackColor = Rail;
            rail.Padding = new Padding(14, 24, 14, 16);
            for (int i = 0; i < 3; i++) rail.RowStyles.Add(new RowStyle(SizeType.Absolute, 49));
            rail.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            rail.RowStyles.Add(new RowStyle(SizeType.Absolute, 49));
            rail.RowStyles.Add(new RowStyle(SizeType.Absolute, 37));
            string[] labels = { "Opname", "Transcriptie", "Notulen", "Instellingen" };
            string[] glyphs = { "\uE720", "\uE8A5", "\uE70B", "\uE713" };
            pageButtons = new StudioButton[labels.Length];
            for (int i = 0; i < labels.Length; i++) {
                int index = i;
                var button = new StudioButton { Navigation = true, OnRail = true, Dock = DockStyle.Fill };
                ConfigureButton(button, labels[i], (s, e) => ShowPage(index), false, glyphs[i]);
                button.Margin = new Padding(0, 0, 0, 5);
                rail.Controls.Add(button, 0, i == 3 ? 4 : i);
                pageButtons[i] = button;
            }
            var privacy = Grid(2, 1);
            privacy.BackColor = Rail;
            privacy.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 32));
            privacy.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            privacy.Controls.Add(IconTile("\uE72E", Rail, RailText), 0, 0);
            var local = Copy("Lokale verwerking", 9);
            local.ForeColor = RailText;
            privacy.Controls.Add(local, 1, 0);
            rail.Controls.Add(privacy, 0, 5);
            return rail;
        }

        Control BuildWorkspace() {
            var layout = Grid(1, 1);
            layout.BackColor = Ink;
            layout.Padding = new Padding(28, 16, 28, 20);
            layout.Controls.Add(pageHost, 0, 0);
            ConfigureButton(save, "Transcriptie exporteren", (s, e) => Export(), false, "\uE896", true);
            save.Width = 42;
            save.Enabled = false;
            renameSpeakers = IconAction("Sprekers controleren", "\uE716", (s, e) => RenameSpeaker());
            renameSpeakers.Enabled = false;
            ConfigureButton(makeNotes, "Maak notulen", (s, e) => GenerateNotes(), true, "\uE8A5");
            makeNotes.Width = 150;
            makeNotes.Enabled = false;

            ConfigureButton(transcriptImport, "Bestand transcriberen  ·  Ctrl+O", ImportFiles, false, "folder");
            transcriptImport.Tinted = true;
            transcriptImport.Size = new Size(276, 40);
            transcriptImport.Enabled = false;
            importFiles.EnabledChanged += (s, e) => transcriptImport.Enabled = importFiles.Enabled;
            var transcriptPanel = EditorPanel("\uE8A5", "Start een opname of kies een audio- of videobestand.",
                out transcript, out transcriptPlaceholder);
            transcript.AccessibleName = "Transcriptie";
            transcriptPanel.Controls.Add(transcriptImport);
            transcriptImport.BringToFront();
            transcriptPanel.Resize += (s, e) => transcriptImport.Location =
                new Point((transcriptPanel.Width - transcriptImport.Width) / 2, transcriptPanel.Height / 2 + 48);
            transcriptPlaceholder.VisibleChanged += (s, e) => UpdateTranscriptImport();

            var notesPanel = EditorPanel("\uE70B", "Hier verschijnen de samenvatting, besluiten en actiepunten na verwerking.",
                out notesBox, out notesPlaceholder);
            notesPreview = DocumentBox();
            notesPreview.AccessibleName = "Conceptnotulen lezen";
            notesPanel.Controls.Add(notesPreview);
            notesPreview.BringToFront();
            notesPlaceholder.BringToFront();
            notesBox.AccessibleName = "Conceptnotulen";
            editNotes = (StudioButton)IconAction("Notulen bewerken", "\uE70F", (s, e) => SetNotesMode(!editingNotes));
            editNotes.Enabled = false;
            pages = new[] {
                BuildRecordingPage(),
                DocumentPage("Transcriptie", "Lees mee en controleer wie aan het woord is.", transcriptPanel, save, renameSpeakers),
                DocumentPage("Notulen", "Lees de conceptnotulen of bewerk ze met het potlood.", notesPanel, makeNotes, editNotes),
                BuildSettingsPage()
            };
            foreach (var page in pages) pageHost.Controls.Add(page);
            ShowPage(0);
            return layout;
        }

        void ShowPage(int index) {
            pageHost.SuspendLayout();
            for (int i = 0; i < pages.Length; i++) {
                if (i != index) pages[i].Hide();
                pageButtons[i].Selected = i == index;
            }
            pages[index].Show();
            pages[index].BringToFront();
            pageHost.ResumeLayout();
            UpdateTranscriptImport();
            UpdateNotesAction();
            if (index == 3 && !installing && !finalizing && capture == null) RefreshModels();
        }

        static TableLayoutPanel PageLayout(string title, string description, params Control[] tools) {
            var page = Grid(1, 2);
            page.RowStyles.Add(new RowStyle(SizeType.Absolute, 88));
            page.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            var header = Grid(2, 2);
            header.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            header.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
            header.RowStyles.Add(new RowStyle(SizeType.Absolute, 49));
            header.RowStyles.Add(new RowStyle(SizeType.Absolute, 25));
            header.Controls.Add(Copy(title, 26, true), 0, 0);
            header.Controls.Add(Copy(description), 0, 1);
            if (tools.Length > 0) {
                var actions = new FlowLayoutPanel { AutoSize = true, WrapContents = false, Anchor = AnchorStyles.Right,
                    Margin = Padding.Empty, FlowDirection = FlowDirection.RightToLeft };
                actions.Controls.AddRange(tools);
                header.Controls.Add(actions, 1, 0);
                header.SetRowSpan(actions, 2);
            }
            page.Controls.Add(header, 0, 0);
            return page;
        }

        Control DocumentPage(string title, string description, Control editor, params Control[] tools) {
            var page = PageLayout(title, description, tools);
            page.Controls.Add(editor, 0, 1);
            return page;
        }

        Control BuildRecordingPage() {
            ConfigureButton(importFiles, "Bestand transcriberen", ImportFiles, false, "folder");
            ((StudioButton)importFiles).Tinted = true;
            importFiles.AccessibleName = "Audio- of videobestanden transcriberen";
            importFiles.Width = 186;
            importFiles.Margin = Padding.Empty;
            importFiles.Enabled = false;
            actionTips.SetToolTip(importFiles, "Audio- of videobestanden transcriberen (Ctrl+O)");
            var page = PageLayout("Nieuwe opname", "Neem je microfoon en pc-geluid tegelijk op.");
            var content = Grid(1, 2);
            content.RowStyles.Add(new RowStyle(SizeType.Absolute, 296));
            content.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            var columns = Grid(2, 1);
            columns.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 53));
            columns.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 47));
            ConfigureButton(refreshAudio, "Audioapparaten vernieuwen", (s, e) => LoadEndpoints(), false, "\uE72C", true);
            var audio = SetupCard(columns, 0, "Audiobronnen", "\uE767", refreshAudio);
            var meeting = SetupCard(columns, 1, "Vergadering", "\uE787");

            AddField(audio, "Microfoon", microphonePicker);
            AddField(audio, "Pc-geluid", outputPicker);
            microphonePicker.SelectedIndexChanged += (s, e) => UpdateAudioSummary();
            outputPicker.SelectedIndexChanged += (s, e) => UpdateAudioSummary();
            info.ForeColor = Muted;
            info.Height = 54;
            info.TextAlign = ContentAlignment.MiddleLeft;
            AddRow(audio, info);

            title.Text = "Teams-vergadering";
            AddField(meeting, "Naam van de vergadering", title);
            var browser = IconAction("Vergaderlink openen in Chrome", "\uE8A7", (s, e) => OpenMeetingLink());
            AddField(meeting, "Teams-link (optioneel)", meetingLink, browser);
            keepAudio.Text = "Bewaar audio na verwerking";
            keepAudio.FlatStyle = FlatStyle.Flat;
            keepAudio.Height = 40;
            keepAudio.Margin = new Padding(0, 16, 0, 0);
            AddRow(meeting, keepAudio);
            content.Controls.Add(columns, 0, 0);

            var fileRoute = Grid(2, 1);
            fileRoute.BackColor = Ink;
            fileRoute.Margin = new Padding(0, 16, 0, 0);
            fileRoute.Padding = new Padding(20, 0, 20, 0);
            fileRoute.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            fileRoute.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, importFiles.Width));
            fileRoute.Controls.Add(Copy("Kies één of meer audio- of videobestanden"), 0, 0);
            importFiles.Anchor = AnchorStyles.Right;
            fileRoute.Controls.Add(importFiles, 1, 0);
            content.Controls.Add(fileRoute, 0, 1);
            page.Controls.Add(content, 0, 1);
            return page;
        }

        static TableLayoutPanel SetupCard(TableLayoutPanel parent, int column, string title,
                                          string glyph = "", Button action = null) {
            var card = new Panel { Dock = DockStyle.Fill, BackColor = Surface, AutoScroll = true, Padding = new Padding(1),
                Margin = new Padding(column == 0 ? 0 : 7, 0, column == 0 ? 7 : 0, 0) };
            Outline(card);
            var stack = Grid(1, 0);
            stack.Dock = DockStyle.Top;
            stack.AutoSize = true;
            stack.Padding = new Padding(20, 20, 20, 16);
            var header = Grid(3, 1);
            header.Height = 40;
            header.Margin = new Padding(0, 0, 0, 12);
            header.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, glyph.Length == 0 ? 0 : 24));
            header.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            header.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, action == null ? 0 : 42));
            if (glyph.Length > 0) {
                var tile = IconTile(glyph, Surface, Muted);
                header.Controls.Add(tile, 0, 0);
            }
            var name = Copy(title, 16, true);
            name.Padding = new Padding(glyph.Length == 0 ? 0 : 8, 0, 0, 0);
            header.Controls.Add(name, 1, 0);
            if (action != null) {
                action.Dock = DockStyle.Fill;
                action.Margin = Padding.Empty;
                header.Controls.Add(action, 2, 0);
            }
            AddRow(stack, header);
            card.Controls.Add(stack);
            parent.Controls.Add(card, column, 0);
            return stack;
        }

        TableLayoutPanel recordingMeters;
        ColumnStyle meterColumn;

        Control BuildTransport() {
            var bar = Grid(4, 1);
            bar.BackColor = Surface;
            bar.Padding = new Padding(28, 12, 28, 12);
            bar.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            meterColumn = new ColumnStyle(SizeType.Absolute, 0);
            bar.ColumnStyles.Add(meterColumn);
            bar.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 120));
            bar.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 162));
            bar.Paint += (s, e) => {
                using (var pen = new Pen(Line)) e.Graphics.DrawLine(pen, 0, 0, bar.Width, 0);
            };
            var metadata = Grid(2, 2);
            metadata.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 15));
            metadata.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            metadata.RowStyles.Add(new RowStyle(SizeType.Percent, 52));
            metadata.RowStyles.Add(new RowStyle(SizeType.Percent, 48));
            var caption = Copy(title.Text, 11, true);
            title.TextChanged += (s, e) => caption.Text = title.Text;
            metadata.Controls.Add(caption, 0, 0);
            metadata.SetColumnSpan(caption, 2);
            metadata.Controls.Add(statusIndicator, 0, 1);
            metadata.Controls.Add(status, 1, 1);
            start.Name = "startRecording";
            ConfigureButton(start, "Start opname", StartRecording, true, "\uE7C8");
            stop.Name = "stopRecording";
            ConfigureButton(stop, "Stop en verwerk", StopRecording, true, "\uE71A");
            ((StudioButton)stop).Destructive = true;
            stop.Enabled = false;
            start.Dock = stop.Dock = DockStyle.Fill;
            start.Margin = stop.Margin = new Padding(0, 3, 0, 3);
            var actions = new Panel { Dock = DockStyle.Fill, Margin = Padding.Empty, BackColor = Surface };
            actions.Controls.Add(start);
            actions.Controls.Add(stop);
            stop.Hide();
            stop.EnabledChanged += (s, e) => UpdateTransport();
            recordingMeters = Grid(2, 2);
            recordingMeters.Margin = new Padding(0, 4, 0, 4);
            recordingMeters.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 72));
            recordingMeters.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            for (int i = 0; i < 2; i++) recordingMeters.RowStyles.Add(new RowStyle(SizeType.Percent, 50));
            recordingMeters.Controls.Add(Copy("Microfoon", 9), 0, 0);
            recordingMeters.Controls.Add(Copy("Pc-geluid", 9), 0, 1);
            micMeter.Paint += (s, e) => PaintMeter(micMeter, e.Graphics, micLevel);
            outputMeter.Paint += (s, e) => PaintMeter(outputMeter, e.Graphics, outputLevel);
            recordingMeters.Controls.Add(micMeter, 1, 0);
            recordingMeters.Controls.Add(outputMeter, 1, 1);
            recordingMeters.Hide();
            bar.Controls.Add(metadata, 0, 0);
            bar.Controls.Add(recordingMeters, 1, 0);
            bar.Controls.Add(elapsed, 2, 0);
            bar.Controls.Add(actions, 3, 0);
            return bar;
        }

        void UpdateTransport() {
            bool recording = stop.Enabled;
            stop.Visible = recording;
            start.Visible = !recording;
            elapsed.ForeColor = recording ? ErrorInk : TextInk;
            meterColumn.Width = recording ? 184 : 0;
            recordingMeters.Visible = recording;
            meterTimer.Enabled = recording;
            if (!recording) micLevel = outputLevel = 0;
            UpdateTranscriptImport();
            UpdateNotesAction();
        }

        void UpdateTranscriptImport() {
            transcriptImport.Visible = transcriptPlaceholder.Visible && !stop.Enabled && capture == null && !finalizing && !installing;
        }

        static RichTextBox DocumentBox() {
            return new RichTextBox { Dock = DockStyle.Fill, ReadOnly = true, DetectUrls = false,
                BorderStyle = BorderStyle.None, BackColor = Surface, ForeColor = TextInk, Font = new Font("Segoe UI", 11F) };
        }

        void UpdateNotesAction() {
            editNotes.Enabled = !notesBox.ReadOnly && !notesPlaceholder.Visible && !finalizing;
        }

        void SetNotesMode(bool edit, bool focus = true) {
            editingNotes = edit;
            if (!edit) RenderNotesPreview();
            notesBox.Visible = edit;
            notesPreview.Visible = !edit;
            editNotes.Glyph = edit ? "\uE73E" : "\uE70F";
            string label = edit ? "Klaar met bewerken" : "Notulen bewerken";
            editNotes.Text = editNotes.AccessibleName = label;
            actionTips.SetToolTip(editNotes, label);
            editNotes.Invalidate();
            if (focus) (edit ? notesBox : notesPreview).Focus();
        }

        void RenderNotesPreview() {
            notesPreview.Clear();
            using (var titleFont = new Font(notesPreview.Font.FontFamily, 20F, FontStyle.Bold))
            using (var sectionFont = new Font(notesPreview.Font.FontFamily, 13F, FontStyle.Bold))
            using (var quoteFont = new Font(notesPreview.Font.FontFamily, 10F)) {
                foreach (string line in notesBox.Lines) {
                    string text = line.TrimStart();
                    Font font = notesPreview.Font;
                    Color color = TextInk;
                    int indent = 0;
                    if (text.StartsWith("# ", StringComparison.Ordinal)) {
                        font = titleFont;
                        text = text.Substring(2);
                    } else if (text.StartsWith("## ", StringComparison.Ordinal)) {
                        font = sectionFont;
                        text = text.Substring(3);
                    } else if (text.StartsWith("> ", StringComparison.Ordinal)) {
                        font = quoteFont;
                        color = Muted;
                        indent = 20;
                        text = text.Substring(2);
                    } else if (text.StartsWith("- ", StringComparison.Ordinal)) {
                        text = "• " + text.Substring(2);
                    }
                    notesPreview.SelectionIndent = indent;
                    notesPreview.SelectionFont = font;
                    notesPreview.SelectionColor = color;
                    notesPreview.SelectedText = text + "\n";
                }
            }
            notesPreview.Select(0, 0);
            notesPreview.ScrollToCaret();
        }

        static Control EditorPanel(string glyph, string empty, out RichTextBox editor, out Label placeholder) {
            var panel = new Panel { Dock = DockStyle.Fill, Margin = Padding.Empty, BackColor = Surface,
                Padding = new Padding(28, 24, 28, 24) };
            Outline(panel);
            editor = DocumentBox();
            placeholder = new Label { Text = empty, Dock = DockStyle.Fill, ForeColor = Muted, BackColor = Surface,
                TextAlign = ContentAlignment.MiddleCenter, Padding = new Padding(20, 42, 20, 0) };
            var message = placeholder;
            message.Paint += (s, e) => {
                var tile = new Rectangle((message.Width - 48) / 2, Math.Max(0, (message.Height - 84) / 2 - 20), 48, 48);
                using (var brush = new SolidBrush(Tint)) e.Graphics.FillEllipse(brush, tile);
                DrawIcon(e.Graphics, glyph, tile, Accent);
            };
            panel.Controls.Add(editor);
            panel.Controls.Add(placeholder);
            placeholder.BringToFront();
            return panel;
        }

        static void AddRow(TableLayoutPanel grid, Control control) {
            int row = grid.RowCount++;
            grid.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            control.Dock = DockStyle.Top;
            grid.Controls.Add(control, 0, row);
        }

        void AddField(TableLayoutPanel grid, string label, Control control, Button action = null) {
            var caption = Copy(label, 10, true);
            caption.Height = 23;
            caption.Margin = new Padding(0, 6, 0, 4);
            AddRow(grid, caption);
            control.AccessibleName = label;
            control.ForeColor = TextInk;
            control.BackColor = Ink;
            var combo = control as ComboBox;
            if (combo != null) {
                combo.DropDownStyle = ComboBoxStyle.DropDownList;
                combo.FlatStyle = FlatStyle.Flat;
                combo.DrawMode = DrawMode.OwnerDrawFixed;
                combo.ItemHeight = 24;
                combo.DrawItem += DrawChoice;
            } else {
                ((TextBox)control).BorderStyle = BorderStyle.None;
            }
            var field = Grid(2, 1);
            field.BackColor = Ink;
            field.Height = 37;
            field.Margin = new Padding(0, 0, 0, 5);
            field.Padding = combo == null
                ? new Padding(9, 1, action == null ? 9 : 1, 1)
                : new Padding(1);
            field.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            field.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, action == null ? 0 : 40));
            control.Anchor = AnchorStyles.Left | AnchorStyles.Right;
            control.Margin = Padding.Empty;
            field.Controls.Add(control, 0, 0);
            if (combo != null) combo.SelectedIndexChanged += (s, e) => actionTips.SetToolTip(combo, combo.Text);
            if (action != null) {
                action.Dock = DockStyle.Fill;
                action.Margin = Padding.Empty;
                field.Controls.Add(action, 1, 0);
            }
            control.GotFocus += (s, e) => field.Invalidate();
            control.LostFocus += (s, e) => field.Invalidate();
            field.Paint += (s, e) => {
                using (var pen = new Pen(control.Focused ? Accent : Line))
                    e.Graphics.DrawRectangle(pen, 0, 0, field.Width - 1, field.Height - 1);
            };
            AddRow(grid, field);
        }

        static void DrawChoice(object sender, DrawItemEventArgs e) {
            var picker = (ComboBox)sender;
            if (e.Index < 0 || e.Index >= picker.Items.Count) return;
            bool selected = (e.State & DrawItemState.Selected) != 0;
            using (var brush = new SolidBrush(selected ? Tint : Ink)) e.Graphics.FillRectangle(brush, e.Bounds);
            TextRenderer.DrawText(e.Graphics, picker.Items[e.Index].ToString(), e.Font, e.Bounds,
                picker.Enabled ? TextInk : Muted, TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);
            e.DrawFocusRectangle();
        }

        Button WindowButton(string glyph, string name, EventHandler click) {
            var button = IconAction(name, glyph, click);
            button.Dock = DockStyle.Fill;
            button.Margin = new Padding(1, 0, 1, 0);
            return button;
        }

        void ToggleMaximize() {
            MaximizedBounds = Screen.FromControl(this).WorkingArea;
            WindowState = WindowState == FormWindowState.Maximized ? FormWindowState.Normal : FormWindowState.Maximized;
        }

        protected override bool ProcessCmdKey(ref Message message, Keys keys) {
            if (keys != (Keys.Control | Keys.O)) return base.ProcessCmdKey(ref message, keys);
            if (importFiles.Enabled) ImportFiles(importFiles, EventArgs.Empty);
            return true;
        }

        protected override void WndProc(ref Message message) {
            base.WndProc(ref message);
            if (message.Msg != 0x84 || WindowState != FormWindowState.Normal || message.Result.ToInt32() != 1) return;
            long value = message.LParam.ToInt64();
            var point = PointToClient(new Point(unchecked((short)value), unchecked((short)(value >> 16))));
            bool left = point.X < 5, right = point.X >= ClientSize.Width - 5;
            bool top = point.Y < 5, bottom = point.Y >= ClientSize.Height - 5;
            int edge = top ? (left ? 13 : right ? 14 : 12)
                     : bottom ? (left ? 16 : right ? 17 : 15)
                     : left ? 10 : right ? 11 : 1;
            message.Result = (IntPtr)edge;
        }

        [System.Runtime.InteropServices.DllImport("user32.dll")]
        static extern bool ReleaseCapture();
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        static extern IntPtr SendMessage(IntPtr window, int message, IntPtr word, IntPtr data);

        readonly Timer meterTimer = new Timer { Interval = 70 };
        readonly Panel micMeter = new Panel { Dock = DockStyle.Fill, Margin = Padding.Empty },
                       outputMeter = new Panel { Dock = DockStyle.Fill, Margin = Padding.Empty };
        float micLevel, outputLevel;
        readonly Button makeNotes = new StudioButton();
        readonly Label notesModelInfo = new Label { Height = 30, ForeColor = Muted };
        Label settingsActivity;
        readonly Button installSpeaker = new StudioButton(), installNotes = new StudioButton();
        string notesState = "missing";
        bool speakerReady;
        bool installing;
        string speakerWarning;
        readonly CheckBox separateSpeakers = new CheckBox { ForeColor = TextInk, Text = "Sprekers groeperen", Checked = true, Height = 32 };
        readonly Label modelInfo = new Label { Height = 28, ForeColor = Muted };
        Button renameSpeakers;

        Control BuildSettingsPage() {
            var page = PageLayout("Instellingen", "Beheer de taal en de modellen op dit apparaat.");
            var body = Grid(2, 2);
            body.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 182));
            body.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            body.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            body.RowStyles.Add(new RowStyle(SizeType.Absolute, 34));
            page.Controls.Add(body, 0, 1);
            var menu = Grid(1, 0);
            menu.Padding = new Padding(0, 0, 12, 0);
            body.Controls.Add(menu, 0, 0);
            var host = new Panel { Dock = DockStyle.Fill, Margin = Padding.Empty, BackColor = Surface, Padding = new Padding(1) };
            Outline(host);
            body.Controls.Add(host, 1, 0);
            string[] names = { "Spraak naar tekst", "Sprekers", "Conceptnotulen" };
            string[] glyphs = { "\uE8A5", "\uE716", "\uE70B" };
            var sections = new TableLayoutPanel[names.Length];
            var nav = new StudioButton[names.Length];
            for (int i = 0; i < names.Length; i++) {
                int index = i;
                var section = Grid(1, 0);
                section.Dock = DockStyle.Top;
                section.AutoSize = true;
                section.Padding = new Padding(22, 16, 22, 16);
                sections[i] = section;
                var scroll = new Panel { Dock = DockStyle.Fill, AutoScroll = true, BackColor = Surface, Visible = i == 0 };
                scroll.Controls.Add(section);
                host.Controls.Add(scroll);
                var sectionTitle = Copy(names[i], 18, true);
                sectionTitle.Height = 44;
                AddRow(section, sectionTitle);
                var button = new StudioButton { Navigation = true };
                ConfigureButton(button, names[i], (s, e) => {
                    for (int j = 0; j < sections.Length; j++) {
                        sections[j].Parent.Visible = index == j;
                        nav[j].Selected = index == j;
                    }
                    sections[index].Parent.BringToFront();
                }, false, glyphs[i]);
                button.Margin = new Padding(0, 0, 0, 4);
                nav[i] = button;
                AddRow(menu, button);
            }
            nav[0].Selected = true;
            var whisper = sections[0];
            AddField(whisper, "Actief Whisper-model", modelPicker);
            AddField(whisper, "Taal en vertaling", languagePicker);
            AddRow(whisper, HelpText("Download een model als de keuzelijst leeg is. Small is een goede eerste keuze."));
            var downloads = Grid(3, 1);
            downloads.Height = 40;
            foreach (string key in new[] { "tiny", "small", "large" }) {
                string label = key == "large" ? "Large v3" : key == "tiny" ? "Tiny" : "Small";
                int index = downloads.Controls.Count;
                downloads.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100F / 3F));
                var button = new StudioButton { Dock = DockStyle.Fill, Navigation = true };
                ConfigureButton(button, label, async (s, e) => await InstallModel(key, page), false, "\uE896");
                button.AccessibleName = "Download " + label;
                actionTips.SetToolTip(button, "Download " + label);
                downloads.Controls.Add(button, index, 0);
            }
            AddRow(whisper, downloads);
            var speakers = sections[1];
            AddRow(speakers, modelInfo);
            AddRow(speakers, separateSpeakers);
            AddRow(speakers, HelpText("Groepeert stemmen na verwerking. Gebruik Sprekers controleren bij de transcriptie om groepen te benoemen en video erbij te bekijken."));
            ConfigureButton(installSpeaker, "Installeer sprekermodel", async (s, e) => await InstallModel("speakers", page), false, "\uE896");
            AddRow(speakers, installSpeaker);
            var notes = sections[2];
            AddRow(notes, notesModelInfo);
            AddRow(notes, HelpText("Qwen maakt conceptnotulen met citaten uit de transcriptie. De download is circa 2,5 GB."));
            ConfigureButton(installNotes, "Installeer llama.cpp en Qwen", async (s, e) => await InstallModel("notes", page), false, "\uE896");
            AddRow(notes, installNotes);
            var refresh = new StudioButton { Navigation = true };
            ConfigureButton(refresh, "Zoek modellen", (s, e) => {
                if (!installing && capture == null && !finalizing) RefreshModels();
                else SetStatus("Modelcontrole is beschikbaar na de verwerking");
            }, false, "\uE72C");
            refresh.Margin = new Padding(0, 14, 0, 0);
            AddRow(menu, refresh);
            settingsActivity = Copy("", 9);
            body.Controls.Add(settingsActivity, 1, 1);
            return page;
        }

        static Label HelpText(string text) {
            return new Label { Text = text, ForeColor = Muted, Height = 56, TextAlign = ContentAlignment.MiddleLeft };
        }

        void UpdateSpeakerStatus() {
            notesModelInfo.Text = notesState == "ready" ? "Qwen GGUF is beschikbaar" : "Installatie nodig voor automatische notulen";
            makeNotes.Enabled = !finalizing && capture == null && notesState == "ready" && finalSegments.Count > 0;
            installNotes.Enabled = notesState != "ready";
            modelInfo.Text = speakerReady ? "Sprekermodel is beschikbaar" : "Installeer het model om stemmen te groeperen";
            separateSpeakers.Enabled = speakerReady;
            installSpeaker.Enabled = !speakerReady;
        }

        void RefreshModels() {
            try { EnsureWorker(); SendWorker("{\"type\":\"models\"}"); SendWorker("{\"type\":\"notes_status\"}"); }
            catch (Exception ex) { SetStatus(ex.Message); }
        }

        async System.Threading.Tasks.Task InstallModel(string key, Control settings) {
            if (installing || capture != null || finalizing) { SetStatus("Rond de actieve verwerking eerst af"); return; }
            installing = true;
            start.Enabled = importFiles.Enabled = false;
            settings.Enabled = false;
            ReportInstallation("Installatie starten…");
            try {
                string error = await System.Threading.Tasks.Task.Run(() => {
                    var psi = new ProcessStartInfo("python", "-u -m meeting_assistant.worker --install " + key) {
                        WorkingDirectory = ProjectRoot(), UseShellExecute = false, CreateNoWindow = true,
                        RedirectStandardError = true, RedirectStandardOutput = true
                    };
                    using (var process = Process.Start(psi)) {
                        var errors = process.StandardError.ReadToEndAsync();
                        string line;
                        while ((line = process.StandardOutput.ReadLine()) != null) {
                            var progress = new System.Web.Script.Serialization.JavaScriptSerializer().Deserialize<Row>(line);
                            string message = progress["message"].ToString();
                            BeginInvoke((Action)(() => ReportInstallation(message)));
                        }
                        string details = errors.GetAwaiter().GetResult();
                        process.WaitForExit();
                        return process.ExitCode == 0 ? null : details.Trim();
                    }
                });
                if (error != null) {
                    if (error.Contains("getaddrinfo") || error.Contains("Failed to establish a new connection"))
                        throw new IOException("De downloadserver is niet bereikbaar. Controleer je internetverbinding en probeer opnieuw.");
                    var lines = error.Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries);
                    throw new InvalidOperationException(lines.Length == 0 ? "De installatie is gestopt." : lines[lines.Length - 1]);
                }
                ReportInstallation("Installatie voltooid. Beschikbaarheid controleren…");
                RefreshModels();
            }
            catch (Exception ex) { ReportInstallation("Installatie mislukt · " + ex.Message); }
            finally {
                installing = false;
                settings.Enabled = true;
                FinishJob();
                UpdateSpeakerStatus();
            }
        }

        void ReportInstallation(string message) {
            settingsActivity.Text = message;
            settingsActivity.ForeColor = message.StartsWith("Installatie mislukt") ? ErrorInk : Muted;
            SetStatus(message);
        }

        static string SegmentLabel(System.Collections.Generic.Dictionary<string,object> segment) {
            object speaker;
            var source = SourceLabel(segment["source"]);
            if (segment.TryGetValue("speaker_name", out speaker) && speaker != null)
                return source == "Vergadering (pc-geluid)" ? speaker.ToString() : source + " · " + speaker;
            if (!segment.TryGetValue("speaker", out speaker) || speaker == null) return source;
            return source == "Vergadering (pc-geluid)" ? speaker.ToString() : source + " · " + speaker;
        }

        Row mediaFiles = new Row();

        void RenameSpeaker() {
            if (finalSegments.Count == 0) return;
            using (var dialog = new Form { Text = "Sprekers controleren", Icon = Icon, Size = new Size(920, 640),
                MinimumSize = new Size(690, 540), StartPosition = FormStartPosition.CenterParent, Font = Font,
                BackColor = Ink, ForeColor = TextInk }) {
                var layout = Grid(2, 1);
                layout.Padding = new Padding(20);
                layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 46));
                layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 54));
                var fields = SetupCard(layout, 0, "Transcriptregels");
                var visual = SetupCard(layout, 1, "Beeld bij deze regel");
                var picker = new StudioPicker();
                var name = new TextBox { MaxLength = 100 };
                var evidence = new Label { Height = 96, ForeColor = TextInk, BackColor = Ink, Padding = new Padding(8) };
                var entireGroup = new CheckBox { Text = "Dezelfde stemgroep in dit bestand bijwerken", ForeColor = TextInk, Height = 44, Checked = true };
                var hint = HelpText("Kies een regel om het bijbehorende videobeeld te laden.");
                var picture = new PictureBox { Height = 224, SizeMode = PictureBoxSizeMode.Zoom, BackColor = Ink };
                AddRow(visual, hint);
                AddRow(visual, picture);
                foreach (var row in finalSegments)
                    picker.Items.Add(TimeSpan.FromSeconds(Convert.ToDouble(row["start"])).ToString(@"hh\:mm\:ss") + "  " + SegmentLabel(row));
                AddField(fields, "Tijdstip en spreker", picker);
                AddRow(fields, evidence);
                AddField(fields, "Bevestigde naam", name);
                AddRow(fields, entireGroup);
                int revision = 0;
                picker.SelectedIndexChanged += async (s, e) => {
                    int current = ++revision;
                    var row = finalSegments[picker.SelectedIndex];
                    evidence.Text = row["text"].ToString();
                    name.Text = row.ContainsKey("speaker_name") ? Convert.ToString(row["speaker_name"]) : "";
                    entireGroup.Enabled = row.ContainsKey("speaker") && row["speaker"] != null;
                    var old = picture.Image;
                    picture.Image = null;
                    if (old != null) old.Dispose();
                    object path;
                    if (!mediaFiles.TryGetValue(row["source"].ToString(), out path)
                        || !VideoExtensions.Contains(Path.GetExtension(path.ToString()))) {
                        hint.Text = "Voor deze audiobron is geen videobeeld beschikbaar.";
                        return;
                    }
                    hint.Text = "Videobeeld laden…";
                    try {
                        var frame = await System.Threading.Tasks.Task.Run(() => ReadFrame(path.ToString(), (Convert.ToDouble(row["start"]) + Convert.ToDouble(row["end"])) / 2));
                        if (current != revision || dialog.IsDisposed) { frame.Dispose(); return; }
                        picture.Image = frame;
                        hint.Text = "OpenCV markeert gedetecteerde gezichten. Gebruik beeld en tekst om te bevestigen wie spreekt.";
                    } catch (Exception ex) {
                        if (current == revision && !dialog.IsDisposed) hint.Text = "Beeld niet beschikbaar. " + ex.Message;
                    }
                };
                var apply = new StudioButton();
                ConfigureButton(apply, "Naam bevestigen", (s, e) => {
                    if (String.IsNullOrWhiteSpace(name.Text)) return;
                    var selected = finalSegments[picker.SelectedIndex];
                    object speaker;
                    selected.TryGetValue("speaker", out speaker);
                    foreach (var row in finalSegments) {
                        object group;
                        if (row == selected || (entireGroup.Checked && speaker != null
                            && Object.Equals(selected["source"], row["source"])
                            && row.TryGetValue("speaker", out group) && Object.Equals(group, speaker)))
                            row["speaker_name"] = name.Text.Trim();
                    }
                    DisplayTranscript(finalSegments);
                    try {
                        SaveTranscript();
                        SetStatus("Sprekernaam opgeslagen");
                        dialog.Close();
                    } catch (Exception ex) { MessageBox.Show(dialog, ex.Message, "Opslaan mislukt"); }
                }, true, "\uE8FB");
                AddRow(fields, apply);
                dialog.AcceptButton = apply;
                dialog.Controls.Add(layout);
                dialog.Shown += (s, e) => picker.SelectedIndex = 0;
                dialog.FormClosed += (s, e) => { revision++; if (picture.Image != null) picture.Image.Dispose(); };
                dialog.ShowDialog(this);
            }
        }

        static readonly System.Collections.Generic.HashSet<string> VideoExtensions =
            new System.Collections.Generic.HashSet<string>(new[] { ".mp4", ".mkv", ".mov", ".webm", ".avi", ".m4v" }, StringComparer.OrdinalIgnoreCase);

        static Bitmap ReadFrame(string path, double seconds) {
            var psi = new ProcessStartInfo("python", "-m meeting_assistant.video_review \"" + path + "\" "
                + seconds.ToString(System.Globalization.CultureInfo.InvariantCulture)) {
                WorkingDirectory = ProjectRoot(), UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true
            };
            using (var process = Process.Start(psi))
            using (var buffer = new MemoryStream()) {
                var errors = process.StandardError.ReadToEndAsync();
                var copying = process.StandardOutput.BaseStream.CopyToAsync(buffer);
                if (!process.WaitForExit(15000)) {
                    process.Kill();
                    process.WaitForExit();
                    throw new IOException("Het laden duurde te lang.");
                }
                copying.GetAwaiter().GetResult();
                if (process.ExitCode != 0) throw new IOException(errors.GetAwaiter().GetResult().Trim());
                buffer.Position = 0;
                using (var image = Image.FromStream(buffer)) return new Bitmap(image);
            }
        }

        void DisplayTranscript(System.Collections.Generic.IEnumerable<Row> rows, bool append = false) {
            if (!append) transcript.Clear();
            using (var heading = new Font(transcript.Font, FontStyle.Bold)) {
                foreach (var row in rows) {
                    var time = TimeSpan.FromSeconds(Convert.ToDouble(row["start"]));
                    transcript.Select(transcript.TextLength, 0);
                    transcript.SelectionFont = heading;
                    transcript.SelectionColor = Accent;
                    transcript.SelectedText = String.Format("{0:00}:{1:00}:{2:00}  {3}\r\n",
                        (int)time.TotalHours, time.Minutes, time.Seconds, SegmentLabel(row));
                    transcript.SelectionFont = transcript.Font;
                    transcript.SelectionColor = TextInk;
                    transcript.SelectedText = row["text"] + "\r\n\r\n";
                }
            }
            transcript.Select(append ? transcript.TextLength : 0, 0);
            if (append) transcript.ScrollToCaret();
        }

        void SaveTranscript() {
            File.WriteAllText(Path.Combine(sessionDir, "transcript.txt"), transcript.Text, Encoding.UTF8);
            File.WriteAllText(Path.Combine(sessionDir, "resultaat.json"), ExportJson(), Encoding.UTF8);
        }

        void LoadEndpoints() {try{var oldMic=microphonePicker.SelectedItem as WasapiCapture.AudioEndpoint;var oldOutput=outputPicker.SelectedItem as WasapiCapture.AudioEndpoint;FillEndpointPicker(microphonePicker,WasapiCapture.ListInputs(),oldMic==null?null:oldMic.Id);FillEndpointPicker(outputPicker,WasapiCapture.ListOutputs(),oldOutput==null?null:oldOutput.Id);UpdateAudioSummary();}catch(Exception ex){info.Text="Audioapparaten konden niet worden gelezen: "+ex.Message;start.Enabled=false;}try{EnsureWorker();}catch(Exception ex){SetStatus("Lokale worker niet beschikbaar · "+ex.Message); ConnectFailed();} }
        static void FillEndpointPicker(ComboBox picker,System.Collections.Generic.List<WasapiCapture.AudioEndpoint> endpoints,string previousId){picker.Items.Clear();int choice=-1;foreach(var endpoint in endpoints){picker.Items.Add(endpoint);if(previousId!=null&&endpoint.Id==previousId)choice=picker.Items.Count-1;if(previousId==null&&endpoint.IsDefault)choice=picker.Items.Count-1;}if(choice<0&&picker.Items.Count>0)choice=0;picker.SelectedIndex=choice;}
        void UpdateAudioSummary(){if(capture!=null||finalizing)return;var mic=microphonePicker.SelectedItem as WasapiCapture.AudioEndpoint;var output=outputPicker.SelectedItem as WasapiCapture.AudioEndpoint;start.Enabled=!installing&&mic!=null&&output!=null&&modelPicker.Items.Count>0;microphonePicker.Enabled=mic!=null;outputPicker.Enabled=output!=null;refreshAudio.Enabled=true;if(mic==null||output==null)info.Text="Kies een beschikbare microfoon en Windows-uitvoer om te kunnen opnemen.";else info.Text="Neemt alle audio van de gekozen Windows-uitvoer op.";}
        void OpenMeetingLink(){Uri uri;if(!Uri.TryCreate(meetingLink.Text.Trim(),UriKind.Absolute,out uri)||(uri.Scheme!="https"&&uri.Scheme!="http")){MessageBox.Show(this,"Vul een geldige Teams-link in die begint met https://.","Vergaderlink",MessageBoxButtons.OK,MessageBoxIcon.Information);return;}string chrome=FindChrome();if(chrome==null){MessageBox.Show(this,"Google Chrome is niet gevonden op deze pc.","Chrome niet gevonden",MessageBoxButtons.OK,MessageBoxIcon.Warning);return;}try{Process.Start(new ProcessStartInfo(chrome,"\""+uri.AbsoluteUri.Replace("\"","\\\"")+"\""){UseShellExecute=false});SetStatus("Vergaderlink geopend in Chrome · handmatige deelname");}catch(Exception ex){MessageBox.Show(this,"Chrome kon de link niet openen: "+ex.Message,"Chrome starten",MessageBoxButtons.OK,MessageBoxIcon.Error);}}
        static string FindChrome(){string[] paths={Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),"Google\\Chrome\\Application\\chrome.exe"),Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),"Google\\Chrome\\Application\\chrome.exe"),Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Google\\Chrome\\Application\\chrome.exe")};foreach(string path in paths)if(File.Exists(path))return path;return null;}
        sealed class ModelChoice { public string Name,Path;public ModelChoice(string n,string p){Name=n;Path=p;}public override string ToString(){return Name;} }
        static string ProjectRoot(){string bin=AppDomain.CurrentDomain.BaseDirectory;return Directory.Exists(Path.Combine(bin,"meeting_assistant"))?bin:Path.GetFullPath(Path.Combine(bin,".."));}
        void EnsureWorker(){if(worker!=null&&!worker.HasExited)return;var psi=new ProcessStartInfo("python", "-u -m meeting_assistant.worker") { UseShellExecute=false, RedirectStandardInput=true, RedirectStandardOutput=true, RedirectStandardError=true, CreateNoWindow=true, WorkingDirectory=ProjectRoot() };worker=new Process();worker.StartInfo=psi;worker.OutputDataReceived+=WorkerOutput;worker.ErrorDataReceived+=(s,a)=>{if(!String.IsNullOrEmpty(a.Data))SetStatus("Whisper: "+a.Data);};worker.Start();worker.BeginOutputReadLine();worker.BeginErrorReadLine();SendWorker("{\"type\":\"configure\",\"language\":\"nl\"}");SendWorker("{\"type\":\"notes_status\"}");}
        void StartRecording(object sender, EventArgs e) {
            try {
                sessionDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "Notula-opnames", DateTime.Now.ToString("yyyy-MM-dd_HH-mm-ss")+"_"+SafeFilePart(title.Text));
                Directory.CreateDirectory(sessionDir); started = DateTime.Now;
                speakerWarning=null;renameSpeakers.Enabled=false;finalizing=false;tracks.Clear();finalSegments.Clear();finalMinutes=null; transcript.Clear(); notesBox.Clear();notesBox.ReadOnly=true;transcript.ForeColor=TextInk;notesBox.ForeColor=TextInk;transcriptPlaceholder.Text="Luistert…\nDe eerste transcriptiebatch verschijnt binnen ongeveer 10 seconden.";transcriptPlaceholder.Visible=true;notesPlaceholder.Text="Notulen volgen na Stop en verwerk.\n\nBesluiten en actiepunten zijn een concept.";notesPlaceholder.Visible=true;
                var mic=microphonePicker.SelectedItem as WasapiCapture.AudioEndpoint;var output=outputPicker.SelectedItem as WasapiCapture.AudioEndpoint;if(mic==null||output==null)throw new Exception("Kies eerst een microfoon en pc-geluidsuitvoer.");
                EnsureWorker();ConfigureWorker();
                capture = new WasapiCapture(sessionDir,mic.Id,output.Id); capture.ChunkReady += CaptureChunk; capture.Start();
                start.Enabled = false; stop.Enabled = true; importFiles.Enabled=false;save.Enabled=false;makeNotes.Enabled=false;languagePicker.Enabled=false;modelPicker.Enabled=false;microphonePicker.Enabled=false;outputPicker.Enabled=false;refreshAudio.Enabled=false;elapsed.Text="00:00:00";clockTimer.Start();ShowPage(1);SetStatus("Opname loopt · lokaal");
            } catch (Exception ex) {if(capture!=null){try{capture.Stop();}catch{}capture=null;}SetStatus("Opname niet gestart");FinishJob();MessageBox.Show(this, ex.Message, "Audiofout", MessageBoxButtons.OK, MessageBoxIcon.Error); }
        }
        void StopRecording(object sender, EventArgs e) {
            finalizing=true;stop.Enabled = false;notesPlaceholder.Text="Opname gestopt. De volledige transcriptie wordt opnieuw verwerkt.\n\nDaarna verschijnen hier de samenvatting, besluiten en actiepunten.";notesPlaceholder.Visible=true;clockTimer.Stop();SetStatus("Eindtranscriptie verwerken · notulen volgen");
            try { capture.Stop(); var fullTracks=capture.FullTracks; capture = null; if(worker==null||worker.HasExited){EnsureWorker();ConfigureWorker();} var finalTracks=new System.Collections.Generic.List<System.Collections.Generic.Dictionary<string,object>>();foreach(var t in fullTracks){var item=new System.Collections.Generic.Dictionary<string,object>{{"path",t.Path},{"source",t.Source},{"offset",0.0}};finalTracks.Add(item);lock(tracksLock)tracks.Add(item);} string jsonTracks=new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(finalTracks); var msg="{\"type\":\"finalize\",\"tracks\":"+jsonTracks+"}"; SendWorker(msg); }
            catch(Exception ex) { capture=null;FinishJob();SetStatus("Verwerking mislukt · audio blijft bewaard"); MessageBox.Show(this,ex.Message,"Verwerkingsfout",MessageBoxButtons.OK,MessageBoxIcon.Error);  }
        }
        void CaptureChunk(object sender, WasapiCapture.AudioChunkEventArgs e) {
            if(IsDisposed)return;
            lock(tracksLock)tracks.Add(new System.Collections.Generic.Dictionary<string,object>{{"path",e.Path},{"source",e.Source},{"offset",e.Offset}});
            BeginInvoke((Action)(()=>SetStatus("Audiobatch verwerken · "+e.Source)));
            try { SendWorker("{\"type\":\"transcribe_chunk\",\"path\":"+Json(e.Path)+",\"source\":"+Json(e.Source)+",\"offset\":"+e.Offset.ToString(System.Globalization.CultureInfo.InvariantCulture)+"}"); }
            catch (IOException ex) { SetStatus("Live transcriptie onderbroken · " + ex.Message); }
        }
        void ConnectFailed() { start.Enabled = importFiles.Enabled = false; }
        void SendWorker(string line) {
            lock (workerLock) {
                if (worker == null || worker.HasExited) throw new IOException("De lokale worker is gestopt.");
                worker.StandardInput.WriteLine(line);
                worker.StandardInput.Flush();
            }
        }
        void WorkerOutput(object sender, DataReceivedEventArgs e){if(String.IsNullOrEmpty(e.Data))return;try{var d=new System.Web.Script.Serialization.JavaScriptSerializer{MaxJsonLength=Int32.MaxValue}.DeserializeObject(e.Data) as System.Collections.Generic.Dictionary<string,object>;if(d==null)return;string type=d["type"] as string;
            BeginInvoke((Action)(() => {
                if (type == "model_list") {
                    workerListReceived = true;
                    var previous = modelPicker.SelectedItem as ModelChoice;
                    modelPicker.Items.Clear();
                    foreach (object raw in AsEnumerable(d["models"])) {
                        var item = raw as System.Collections.Generic.Dictionary<string,object>;
                        if (item != null) modelPicker.Items.Add(new ModelChoice(item["name"].ToString(), item["pathOrId"].ToString()));
                    }
                    if (modelPicker.Items.Count > 0) modelPicker.SelectedIndex = 0;
                    if (previous != null)
                        foreach (ModelChoice item in modelPicker.Items)
                            if (item.Path == previous.Path) modelPicker.SelectedItem = item;
                    speakerReady = d.ContainsKey("speaker_ready") && Object.Equals(d["speaker_ready"], true);
                    UpdateSpeakerStatus();
                    if (capture == null && !finalizing) {
                        modelPicker.Enabled = modelPicker.Items.Count > 0;
                        importFiles.Enabled = !installing && modelPicker.Enabled;
                        UpdateAudioSummary();
                        SetStatus(modelPicker.Enabled ? "Gereed · lokale verwerking" : "Installeer een Whisper-model via Instellingen");
                    }
                } else if (type == "segment") {
                    var row = d["segment"] as System.Collections.Generic.Dictionary<string,object>;
                    transcriptPlaceholder.Visible = false;
                    DisplayTranscript(new[] { row }, true);
                } else if (type == "progress") {
                    SetStatus(d["message"].ToString());
                } else if (type == "warning") {
                    speakerWarning = d["message"].ToString();
                    SetStatus(speakerWarning);
                } else if (type == "notes_status") {
                    notesState = d["status"].ToString();
                    UpdateSpeakerStatus();
                } else if (type == "notes_result") {
                    DisplayNotes((Row)d["minutes"]);
                } else if (type == "final_result") {
                    DisplayFinalResult(d);
                } else if (type == "error") {
                    SetStatus("Verwerking mislukt · " + d["message"]);
                    if (capture == null && (!d.ContainsKey("command") || !Object.Equals(d["command"], "transcribe_chunk"))) {
                        notesPlaceholder.Text = Object.Equals(d.ContainsKey("command") ? d["command"] : null, "notes")
                            ? "Notulen maken mislukt. De transcriptie is beschikbaar. Controleer de melding en probeer opnieuw."
                            : "Verwerking mislukt. Zie de status onderaan.";
                        FinishJob();
                    }
                }
            }));
            } catch (Exception ex) { SetStatus("Workerfout · " + ex.Message); }
        }

        void FinishJob() {
            finalizing = false;
            stop.Enabled = false;
            UpdateTransport();
            modelPicker.Enabled = modelPicker.Items.Count > 0;
            importFiles.Enabled = modelPicker.Enabled;
            languagePicker.Enabled = true;
            save.Enabled = !String.IsNullOrWhiteSpace(notesBox.Text) || finalSegments.Count > 0;
            renameSpeakers.Enabled = finalSegments.Count > 0;
            UpdateAudioSummary();
        }
        void ImportFiles(object sender,EventArgs e){using(var dialog=new OpenFileDialog()){dialog.Title="Audio- of videobestanden kiezen";dialog.Filter="Audio en video|*.wav;*.mp3;*.m4a;*.aac;*.flac;*.ogg;*.opus;*.wma;*.mp4;*.mkv;*.mov;*.webm|Alle bestanden|*.*";dialog.Multiselect=true;if(dialog.ShowDialog(this)!=DialogResult.OK)return;try{if(title.Text=="Teams-vergadering")title.Text=dialog.FileNames.Length==1?Path.GetFileNameWithoutExtension(dialog.FileNames[0]):dialog.FileNames.Length+" bestanden";sessionDir=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),"Notula-opnames",DateTime.Now.ToString("yyyy-MM-dd_HH-mm-ss")+"_bestanden");Directory.CreateDirectory(sessionDir);speakerWarning=null;renameSpeakers.Enabled=false;lock(tracksLock)tracks.Clear();finalizing=true;finalSegments.Clear();finalMinutes=null;transcript.Clear();notesBox.Clear();notesBox.ReadOnly=true;transcriptPlaceholder.Text="Bestanden worden lokaal getranscribeerd…";transcriptPlaceholder.Visible=true;notesPlaceholder.Text="Notulen verschijnen na verwerking van alle bestanden.";notesPlaceholder.Visible=true;start.Enabled=false;stop.Enabled=false;importFiles.Enabled=false;save.Enabled=false;makeNotes.Enabled=false;languagePicker.Enabled=false;EnsureWorker();ConfigureWorker();SendWorker("{\"type\":\"transcribe_files\",\"paths\":"+new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(dialog.FileNames)+"}");ShowPage(1);SetStatus("Bestanden transcriberen · lokaal");}catch(Exception ex){finalizing=false;FinishJob();MessageBox.Show(this,ex.Message,"Importeren mislukt",MessageBoxButtons.OK,MessageBoxIcon.Error);}}}
        void ConfigureWorker(){var selected=modelPicker.SelectedItem as ModelChoice;string choice=languagePicker.SelectedItem==null?"Nederlands":languagePicker.SelectedItem.ToString();string language=choice=="Nederlands"?"nl":choice=="Engels"?"en":null;string task=choice=="Vertaal naar Engels"?"translate":"transcribe";string lang=language==null?"null":Json(language);SendWorker("{\"type\":\"configure\",\"language\":"+lang+",\"task\":"+Json(task)+",\"diarize\":"+(speakerReady&&separateSpeakers.Checked?"true":"false")+",\"model\":"+(selected==null?"null":Json(selected.Path))+"}");}
        void DisplayFinalResult(Row result) {
            try {
                finalSegments.Clear();
                mediaFiles = result.ContainsKey("media") ? (Row)result["media"] : new Row();
                foreach (object raw in AsEnumerable(result["segments"]))
                    if (raw is Row) finalSegments.Add((Row)raw);
                transcriptPlaceholder.Text = "Geen spraak herkend";
                transcriptPlaceholder.Visible = finalSegments.Count == 0;
                DisplayTranscript(finalSegments);
                notesPlaceholder.Text = "Open Instellingen om het lokale notulenmodel klaar te zetten.";
                if (result.ContainsKey("diarized") && Object.Equals(result["diarized"], true) && speakerWarning == null)
                    speakerWarning = "Sprekers toegewezen aan " + result["labeled"] + " van " + finalSegments.Count + " tekstregels";
                SaveTranscript();
                CleanRecordingTracks();
                if (notesState == "ready" && finalSegments.Count > 0) GenerateNotes();
                else {
                    if (finalSegments.Count == 0) notesPlaceholder.Text = "Geen spraak om samen te vatten";
                    SetStatus(speakerWarning ?? "Transcriptie opgeslagen");
                    FinishJob();
                }
            } catch (Exception ex) {
                SetStatus("Transcriptie opslaan mislukt · " + ex.Message);
                FinishJob();
            }
        }

        void CleanRecordingTracks() {
            lock (tracksLock) {
                foreach (var track in tracks) {
                    string path = track["path"].ToString();
                    string name = Path.GetFileName(path);
                    if (keepAudio.Checked && !name.StartsWith("mic-") && !name.StartsWith("meeting-")) continue;
                    try { File.Delete(path); } catch (IOException) { } catch (UnauthorizedAccessException) { }
                }
                tracks.Clear();
            }
        }

        void GenerateNotes() {
            if (finalSegments.Count == 0) return;
            if (!notesBox.ReadOnly && !String.IsNullOrWhiteSpace(notesBox.Text)
                && MessageBox.Show(this, "De bestaande conceptnotulen vervangen?", "Opnieuw genereren", MessageBoxButtons.YesNo) != DialogResult.Yes) return;
            try {
                EnsureWorker();
                finalizing = true;
                importFiles.Enabled = start.Enabled = save.Enabled = makeNotes.Enabled = renameSpeakers.Enabled = false;
                refreshAudio.Enabled = microphonePicker.Enabled = outputPicker.Enabled = false;
                notesPlaceholder.Text = "Qwen leest de transcriptie op dit apparaat";
                notesPlaceholder.Visible = true;
                var serializer = new System.Web.Script.Serialization.JavaScriptSerializer { MaxJsonLength = Int32.MaxValue };
                SendWorker(serializer.Serialize(new Row { { "type", "notes" }, { "segments", finalSegments } }));
                SetStatus("Lokaal notulenmodel laden");
            } catch (Exception ex) {
                notesPlaceholder.Text = "Notulen maken mislukt. " + ex.Message;
                FinishJob();
            }
        }

        void DisplayNotes(Row minutes) {
            try {
                var body = new StringBuilder("# " + title.Text + "\r\n\r\n## " + minutes["summary"] + "\r\n\r\n");
                AppendItems(body, minutes["points"]);
                body.Append("\r\n## Besluiten\r\n\r\n");
                AppendItems(body, minutes["decisions"]);
                body.Append("\r\n## Actiepunten\r\n\r\n");
                AppendItems(body, minutes["action_items"]);
                foreach (object note in AsEnumerable(minutes["uncertainties"])) body.Append("\r\n" + note + "\r\n");
                finalMinutes = minutes;
                notesBox.Text = body.ToString();
                notesBox.ReadOnly = false;
                SetNotesMode(false, false);
                ShowPage(2);
                notesPlaceholder.Visible = false;
                File.WriteAllText(Path.Combine(sessionDir, "notulen.md"), notesBox.Text, Encoding.UTF8);
                SaveTranscript();
                SetStatus(speakerWarning ?? "Conceptnotulen opgeslagen");
            } catch (Exception ex) {
                SetStatus("Notulen opslaan mislukt · " + ex.Message);
            } finally { FinishJob(); }
        }

        void SetStatus(string text) {
            if (IsDisposed) return;
            if (InvokeRequired) { BeginInvoke((Action)(() => SetStatus(text))); return; }
            status.Text = text;
            status.ForeColor = text.IndexOf("fout", StringComparison.OrdinalIgnoreCase) >= 0
                || text.IndexOf("mislukt", StringComparison.OrdinalIgnoreCase) >= 0 ? ErrorInk
                : stop.Enabled ? ErrorInk : finalizing || installing ? Accent : Muted;
            statusIndicator.Invalidate();
            actionTips.SetToolTip(status, text);
            UpdateTransport();
        }

        static IEnumerable AsEnumerable(object value){return value as IEnumerable ?? new object[0];}
        static void AppendItems(StringBuilder b, object o) { foreach(object raw in AsEnumerable(o)){var x=raw as System.Collections.Generic.Dictionary<string,object>;if(x!=null&&x.ContainsKey("text")) { b.Append("- ").Append(x["text"]); if (x.ContainsKey("owner") && x["owner"] != null) b.Append(" · ").Append(x["owner"]); if (x.ContainsKey("deadline") && x["deadline"] != null) b.Append(" · ").Append(x["deadline"]); b.AppendLine(); if (x.ContainsKey("evidence") && x["evidence"] != null) b.Append("  > [").Append(x["source"]).Append(" · ").Append(Convert.ToDouble(x["source_start"]).ToString("0.0")).Append(" s] ").AppendLine(x["evidence"].ToString()); }} }
        static string Json(string value) { return "\""+value.Replace("\\","\\\\").Replace("\"","\\\"")+"\""; }
        static string SafeFilePart(string value){if(String.IsNullOrWhiteSpace(value))return "vergadering";foreach(char c in Path.GetInvalidFileNameChars())value=value.Replace(c,'_');return value.Trim().TrimEnd('.');}
        static string SourceLabel(object source) { string value=source==null?"":source.ToString();return value=="mic"?"Jij (microfoon)":value=="meeting"?"Vergadering (pc-geluid)":value; }
        void Export(){if(finalSegments.Count==0&&String.IsNullOrWhiteSpace(notesBox.Text))return;using(var dialog=new SaveFileDialog()){dialog.Title="Transcriptie exporteren";dialog.Filter="Markdown|*.md|Tekst|*.txt|SubRip-ondertitels|*.srt|WebVTT-ondertitels|*.vtt|JSON|*.json|HTML|*.html";dialog.FilterIndex=1;dialog.FileName=SafeFilePart(title.Text)+".md";if(dialog.ShowDialog(this)!=DialogResult.OK)return;string ext=Path.GetExtension(dialog.FileName).ToLowerInvariant();string content=ext==".srt"?ExportSubtitles(false):ext==".vtt"?ExportSubtitles(true):ext==".json"?ExportJson():ext==".html"?ExportHtml():ext==".txt"?notesBox.Text+"\r\n\r\nTRANSCRIPTIE\r\n\r\n"+transcript.Text:notesBox.Text+"\r\n\r\n## Transcriptie\r\n\r\n"+transcript.Text;try { File.WriteAllText(dialog.FileName,content,new UTF8Encoding(ext==".srt")); SetStatus("Export opgeslagen · "+Path.GetFileName(dialog.FileName)); } catch (Exception ex) { MessageBox.Show(this, ex.Message, "Export mislukt"); }}}
        string ExportSubtitles(bool webVtt){var b=new StringBuilder();if(webVtt)b.Append("WEBVTT\r\n\r\n");for(int i=0;i<finalSegments.Count;i++){var s=finalSegments[i];double start=Convert.ToDouble(s["start"]),end=Convert.ToDouble(s["end"]);if(!webVtt)b.Append(i+1).Append("\r\n");b.Append(SubtitleTime(start,webVtt)).Append(" --> ").Append(SubtitleTime(end,webVtt)).Append("\r\n").Append(SegmentLabel(s)).Append(": ").Append(s["text"]).Append("\r\n\r\n");}return b.ToString();}
        static string SubtitleTime(double seconds,bool webVtt){long ms=Math.Max(0,(long)Math.Round(seconds*1000));long h=ms/3600000, m=(ms/60000)%60, s=(ms/1000)%60, frac=ms%1000;return String.Format(System.Globalization.CultureInfo.InvariantCulture,"{0:00}:{1:00}:{2:00}{3}{4:000}",h,m,s,webVtt?'.':',',frac);}
        string ExportJson(){var data=new System.Collections.Generic.Dictionary<string,object>{{"title",title.Text},{"minutes",finalMinutes},{"notes_markdown",notesBox.Text},{"transcript",finalSegments}};return new System.Web.Script.Serialization.JavaScriptSerializer{MaxJsonLength=Int32.MaxValue}.Serialize(data);}
        string ExportHtml(){var b=new StringBuilder("<!doctype html><html lang=\"nl\"><meta charset=\"utf-8\"><title>");b.Append(System.Security.SecurityElement.Escape(title.Text)).Append("</title><body><h1>").Append(System.Security.SecurityElement.Escape(title.Text)).Append("</h1><h2>Notulen</h2><pre>").Append(System.Security.SecurityElement.Escape(notesBox.Text)).Append("</pre><h2>Transcriptie</h2><pre>").Append(System.Security.SecurityElement.Escape(transcript.Text)).Append("</pre></body></html>");return b.ToString();}
        static Control FindControl(Control root,string name){foreach(Control c in root.Controls){if(c.Name==name)return c;var child=FindControl(c,name);if(child!=null)return child;}return null;}
        public static int SelfTest() { using(var form=new MainForm()){var startButton=FindControl(form,"startRecording") as Button;var stopButton=FindControl(form,"stopRecording") as Button;if(startButton==null||stopButton==null||!startButton.Enabled||stopButton.Enabled){Console.Error.WriteLine("WinForms initial state failed.");return 1;}var parsed=new System.Web.Script.Serialization.JavaScriptSerializer().DeserializeObject("{\"items\":[{\"text\":\"ok\"}]}") as System.Collections.Generic.Dictionary<string,object>;var values=AsEnumerable(parsed["items"]);var enumerator=values.GetEnumerator();if(!enumerator.MoveNext()){Console.Error.WriteLine("JSON array decoding failed.");return 1;}Console.WriteLine("WinForms state and JSON-array decoding: OK");return 0;} }
        public static int StartupCheck(){Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);Exception failure=null;System.Threading.ThreadExceptionEventHandler handler=(s,e)=>{failure=e.Exception;};Application.ThreadException+=handler;using(var form=new MainForm()){form.Opacity=0;form.ShowInTaskbar=false;var timer=new Timer{Interval=5000};timer.Tick+=(s,e)=>{timer.Stop();form.Close();};timer.Start();Application.Run(form);timer.Dispose();if(failure==null&&!form.workerListReceived)failure=new Exception("Lokale worker gaf geen modeloverzicht terug.");}Application.ThreadException-=handler;if(failure!=null){Console.Error.WriteLine(failure.ToString());return 4;}Console.WriteLine("GUI startup en worker-modeloverzicht: OK");return 0;}
    }
}
