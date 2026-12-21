// SPDX-License-Identifier: GPL-3.0-only
// Windows Forms bootstrapper. All shell code is in Rust.
using Microsoft.Win32;
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security.Principal;
using System.Windows.Forms;

[assembly: AssemblyVersion("0.13.0.0")]
[assembly: AssemblyProduct("WinFerris Setup")]
[assembly: AssemblyCompany("ccjakje")]

sealed class Setup : Form {
    const string Policy = @"Software\Microsoft\Windows\CurrentVersion\Policies\System";
    const string Caption = "WinFerris Setup";
    static readonly string Root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Programs\WinFerris");
    static readonly string App = Path.Combine(Root, "WinFerris.exe");
    static readonly string Recovery = Path.Combine(Root, "WinFerris-Setup.exe");
    static readonly string Command = "\"" + App + "\" --shell";
    static readonly string LegacyCommand = "\"" + Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Programs\WinRust\WinRust.exe") + "\" --shell";
    static readonly string Sid = WindowsIdentity.GetCurrent().User.Value;
    readonly Label status = new Label();

    static byte[] Payload() {
        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("WinFerris.exe"))
        using (var copy = new MemoryStream()) {
            stream.CopyTo(copy);
            var bytes = copy.ToArray();
            if (bytes.Length < 4096 || bytes[0] != 77 || bytes[1] != 90) throw new InvalidDataException("Invalid WinFerris package.");
            return bytes;
        }
    }

    static void Write(string file, byte[] bytes) {
        if (File.Exists(file) && File.ReadAllBytes(file).SequenceEqual(bytes)) return;
        var temp = file + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try {
            File.WriteAllBytes(temp, bytes);
            if (!File.ReadAllBytes(temp).SequenceEqual(bytes)) throw new IOException("Package verification failed.");
            if (File.Exists(file)) File.Replace(temp, file, null);
            else File.Move(temp, file);
        } finally { if (File.Exists(temp)) File.Delete(temp); }
    }

    static readonly bool IdentityTest=Assembly.GetExecutingAssembly().GetManifestResourceNames().Contains("WinFerris.msix");
    static void RegisterTestIdentity() {
        if (!Confirm("Install the development build for this account and request registration of its unsigned test MSIX? This does not change the sign-in shell.")) return;
        Install();
        using (var proc = Process.Start(new ProcessStartInfo(App, "--register-test-identity"){UseShellExecute=false})) {
            proc.WaitForExit();
            if(proc.ExitCode==0) MessageBox.Show("Registered. Restart WinFerris and choose Allow Windows notifications in the standalone notification center.",Caption);
        }
    }
    static void Install() { Extract(Root); }
    static void Extract(string root) {
        Directory.CreateDirectory(root);
        Write(Path.Combine(root,"WinFerris-Setup.exe"), File.ReadAllBytes(Application.ExecutablePath));
        Write(Path.Combine(root,"LICENSE"), ReadLicense());
        Write(Path.Combine(root,"WinFerris.exe"), Payload());
        if (IdentityTest) {
            using(var input=Assembly.GetExecutingAssembly().GetManifestResourceStream("WinFerris.msix"))
            using(var buffer=new MemoryStream()){
                input.CopyTo(buffer);
                Write(Path.Combine(root,"WinFerris.msix"),buffer.ToArray());
            }
        }
    }

    static byte[] ReadLicense() {
        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("LICENSE"))
        using (var copy = new MemoryStream()) { stream.CopyTo(copy); return copy.ToArray(); }
    }

    static string Read() {
        using (var key = Registry.CurrentUser.OpenSubKey(Policy)) {
            if (key == null) return null;
            var raw = key.GetValue("Shell",null,RegistryValueOptions.DoNotExpandEnvironmentNames);
            return raw == null ? null : raw as string ?? "<other policy>";
        }
    }

    static bool ShouldChange(string current, bool enable) {
        if (String.Equals(current, LegacyCommand, StringComparison.OrdinalIgnoreCase)) return true;
        if (current != null && !String.Equals(current, Command, StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("Another custom shell policy is already set. It was left unchanged.");
        return enable != (current != null);
    }

    static void PolicyChange(bool enable) {
        if (!ShouldChange(Read(), enable)) return;
        if (enable && (!File.Exists(Recovery) || !File.ReadAllBytes(App).SequenceEqual(Payload())))
            throw new IOException("Install this version before enabling WinFerris.");
        using (var key = Registry.CurrentUser.CreateSubKey(Policy)) {
            if (!ShouldChange(Read(), enable)) return;
            if (enable) key.SetValue("Shell", Command, RegistryValueKind.String);
            else key.DeleteValue("Shell", true);
        }
        if (ShouldChange(Read(),enable)) throw new IOException("Windows did not apply the requested setting.");
    }

    static bool Confirm(string question) {
        return MessageBox.Show(question, Caption, MessageBoxButtons.YesNo, MessageBoxIcon.Warning,MessageBoxDefaultButton.Button2)==DialogResult.Yes;
    }
    void Change(bool enable) {
        if (!ShouldChange(Read(),enable)) { Status(); return; }
        if (enable && Registry.GetValue(@"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion","EditionID","").ToString().StartsWith("Core", StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("The Custom User Interface policy is unsupported on Windows Home. Use Run alongside Explorer.");
        if (!Confirm(enable ?
            "Use WinFerris instead of Explorer for this account at next sign-in?\n\nExperimental. Notifications and desktop features are incomplete. Keep this installer for recovery. Ctrl+Shift+Esc opens Task Manager. Use Run new task to open\n"+Recovery :
            "Restore Windows Explorer at next sign-in for this account?")) return;
        if (enable) Install();
        try { PolicyChange(enable); }
        catch (UnauthorizedAccessException) { Elevated(enable); }
        catch (System.Security.SecurityException) { Elevated(enable); }
        Status();
        MessageBox.Show("The change applies at the next sign-in. Save your work before signing out.",Caption);
    }

    static void Elevated(bool enable) {
        var info = new ProcessStartInfo(Application.ExecutablePath,(enable?"--enable ":"--restore ")+Sid);
        info.UseShellExecute=true;
        info.Verb="runas";
        using(var p=Process.Start(info)) {
            p.WaitForExit();
            if (p.ExitCode!=0 || ShouldChange(Read(),enable)) throw new IOException("Could not change the shell for this account.");
        }
    }
    void Status() {
        string value=Read();
        status.Text="Next sign-in   ·   "+(value==null?"Windows Explorer":String.Equals(value,Command,StringComparison.OrdinalIgnoreCase)?"WinFerris":String.Equals(value,LegacyCommand,StringComparison.OrdinalIgnoreCase)?"WinRust (previous version)":"Other custom shell");
    }
    void AddButton(int top,string text,Action action) {
        var b=new Button { Left=26,Top=top,Width=440,Height=40,Text=text,FlatStyle=FlatStyle.Flat,BackColor=Color.FromArgb(48,49,53),TextAlign=ContentAlignment.MiddleLeft,Padding=new Padding(9,0,0,0) };
        b.FlatAppearance.BorderColor=Color.FromArgb(68,69,74);
        b.Click+=delegate { try { action(); } catch(Exception e) { Error(e); } };
        Controls.Add(b);
    }
    static void Error(Exception e) { MessageBox.Show(e.Message,Caption,MessageBoxButtons.OK,MessageBoxIcon.Error); }
    Setup() {
        Text=Caption; Font=new Font("Segoe UI",10); AutoScaleMode=AutoScaleMode.Dpi;
        ClientSize=new Size(492,IdentityTest ? 450 : 402); StartPosition=FormStartPosition.CenterScreen;
        FormBorderStyle=FormBorderStyle.FixedDialog; MaximizeBox=false;
        BackColor=Color.FromArgb(30,31,34); ForeColor=Color.WhiteSmoke;
        Controls.Add(new Label{Left=26,Top=20,Width=440,Height=40,Text="WinFerris   0.13.0",Font=new Font("Segoe UI Semibold",19)});
        status.SetBounds(28,66,440,27);status.ForeColor=Color.LightSkyBlue;Controls.Add(status);Status();
        AddButton(104,"Install or update for this account",delegate {Install();MessageBox.Show("Installed in "+Root+"\nSign-in settings are unchanged.",Caption);});
        AddButton(152,"Run alongside Explorer",delegate { Install(); Process.Start(App); });
        AddButton(200,"Use WinFerris at next sign-in   ·   Experimental",delegate { Change(true); });
        AddButton(248,"Restore Windows Explorer at next sign-in",delegate { Change(false); });
        if(IdentityTest) AddButton(296,"Register optional notification package (test)",RegisterTestIdentity);
        Controls.Add(new Label{Left=28,Top=IdentityTest ? 358 : 310,Width=438,Height=79,Text="Recovery   ·   Ctrl+Shift+Esc → Run new task\r\n"+Recovery,ForeColor=Color.Silver});
    }
    [STAThread] static int Main(string[] args) {
        try {
            Application.EnableVisualStyles();
            if (args.Length==1 && args[0]=="--preview") {
                using (var form = new Setup())
                using (var bitmap = new Bitmap(form.Width,form.Height)) {
                    form.Opacity=0; form.ShowInTaskbar=false; form.Show(); form.Refresh();
                    form.DrawToBitmap(bitmap,new Rectangle(Point.Empty,form.Size));
                    bitmap.Save(Path.Combine(Environment.CurrentDirectory,"target","setup-preview.png"),System.Drawing.Imaging.ImageFormat.Png);
                }
                return 0;
            }
            if (args.Length==1 && args[0]=="--verify") {
                if(!ShouldChange(LegacyCommand,false) || !ShouldChange(LegacyCommand,true) || ShouldChange(Command,true) || ShouldChange(null,false)) return 1;
                string folder=Path.Combine(Path.GetTempPath(),"WinFerris-test-"+Guid.NewGuid().ToString("N"));
                try {
                    Extract(folder);
                    Extract(folder);
                    if(!File.ReadAllBytes(Path.Combine(folder,"WinFerris.exe")).SequenceEqual(Payload())) return 1;
                } finally {
                    foreach (var name in new[]{"WinFerris.exe","WinFerris-Setup.exe","WinFerris.msix","LICENSE"}) File.Delete(Path.Combine(folder,name));
                    Directory.Delete(folder);
                }
                if (Payload().Length==0 || ReadLicense().Length==0 || !ShouldChange(null,true) || !ShouldChange(Command,false) || ShouldChange(Command,true) || ShouldChange(null,false)) return 1;
                try { ShouldChange("other.exe",true);return 1; } catch(InvalidOperationException) {}
                return 0;
            }
            if (args.Length==2 && (args[0]=="--enable" || args[0]=="--restore")) {
                if (args[1]!=Sid) throw new InvalidOperationException("Elevation must use the same Windows account.");
                if (!Confirm(args[0]=="--enable"?"Apply WinFerris as the sign-in shell for this account?":"Remove the WinFerris sign-in policy for this account?")) return 1;
                PolicyChange(args[0]=="--enable");return 0;
            }
            Application.Run(new Setup());return 0;
        }catch(Exception e){if(args.Length==0)Error(e);return 1;}
    }
}
