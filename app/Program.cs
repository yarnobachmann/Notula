using System;
using System.Windows.Forms;

namespace MeetingNotula {
    static class Program {
        [STAThread]
        static int Main(string[] args) {
            if (args.Length > 0 && args[0] == "--self-test") return MainForm.SelfTest();
            if (args.Length > 0 && args[0] == "--startup-check") return MainForm.StartupCheck();
            if (args.Length > 0 && args[0] == "--audio-check") return WasapiCapture.AudioCheck();
            if (args.Length > 0 && args[0] == "--capture-check") return WasapiCapture.CaptureCheck(args.Length > 1 ? args[1] : "3");
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new MainForm());
            return 0;
        }
    }
}
