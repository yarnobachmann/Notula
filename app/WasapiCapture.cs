using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace MeetingNotula {
    public sealed class WasapiCapture {
        const int CLSCTX_ALL=23, AUDCLNT_SHAREMODE_SHARED=0, LOOPBACK=0x00020000;
        const int BUFFERFLAGS_SILENT=2;
        const long REFTIMES_PER_SEC=10000000;
        readonly string root;
        public event EventHandler<AudioChunkEventArgs> ChunkReady;
        public readonly List<AudioChunkEventArgs> FullTracks=new List<AudioChunkEventArgs>();
        CaptureStream mic, render;
        public float MicrophonePeak { get { return mic == null ? 0 : mic.Peak; } }
        public float OutputPeak { get { return render == null ? 0 : render.Peak; } }
        readonly string microphoneId, renderId;
        public WasapiCapture(string path,string selectedMicrophoneId=null,string selectedRenderId=null) { root=path;microphoneId=selectedMicrophoneId;renderId=selectedRenderId; }
        public void Start() {
            mic=new CaptureStream(DataFlow.Capture,root,"mic",microphoneId,OnChunk);
            render=new CaptureStream(DataFlow.Render,root,"meeting",renderId,OnChunk);
            try { mic.Start(); render.Start(); }
            catch { Stop(); throw; }
        }
        public void Stop() {
            Exception failure=null;
            if(render!=null){try{render.Stop();}catch(Exception e){failure=e;}render=null;}
            if(mic!=null){try{mic.Stop();}catch(Exception e){if(failure==null)failure=e;}mic=null;}
            if(failure==null){foreach(string source in new[]{"mic","meeting"}){string full=CreateFullTrack(root,source);if(full!=null)FullTracks.Add(new AudioChunkEventArgs(source,full,0));}}
            if(failure!=null)throw failure;
        }
        static string CreateFullTrack(string folder,string source){
            string[] chunks=Directory.GetFiles(folder,source+"-*.wav");Array.Sort(chunks,StringComparer.Ordinal);if(chunks.Length==0)return null;
            byte[] first=File.ReadAllBytes(chunks[0]);int fmtSize=BitConverter.ToInt32(first,16);int dataOffset=20+fmtSize+8;if(first.Length<dataOffset||Encoding.ASCII.GetString(first,0,4)!="RIFF")throw new InvalidDataException("Ongeldige WAV-batch: "+chunks[0]);
            string full=Path.Combine(folder,source=="mic"?"microfoon.wav":"pc-audio.wav");using(var output=new FileStream(full,FileMode.Create,FileAccess.ReadWrite,FileShare.Read)){
                output.Write(first,0,dataOffset);foreach(string chunk in chunks){byte[] bytes=File.ReadAllBytes(chunk);if(bytes.Length<dataOffset||BitConverter.ToInt32(bytes,16)!=fmtSize||!EqualFormat(first,bytes,dataOffset))throw new InvalidDataException("Audioformaat is gewijzigd tussen batches.");output.Write(bytes,dataOffset,bytes.Length-dataOffset);}
                long dataLength=output.Length-dataOffset;using(var writer=new BinaryWriter(output,Encoding.ASCII,true)){output.Position=4;writer.Write((int)(output.Length-8));output.Position=dataOffset-4;writer.Write((int)dataLength);writer.Flush();}
            }return full;
        }
        static bool EqualFormat(byte[] a,byte[] b,int count){if(b.Length<count)return false;for(int i=0;i<4;i++)if(a[i]!=b[i])return false;for(int i=8;i<count-4;i++)if(a[i]!=b[i])return false;return true;}
        void OnChunk(string source,string path,double offset){var handler=ChunkReady;if(handler!=null)handler(this,new AudioChunkEventArgs(source,path,offset));}
        public static List<AudioEndpoint> ListInputs(){return Enumerate(DataFlow.Capture);}
        public static List<AudioEndpoint> ListOutputs(){return Enumerate(DataFlow.Render);}
        public static string DescribeEndpoints() {
            try { var inputs=ListInputs();var outputs=ListOutputs();if(inputs.Count==0||outputs.Count==0)return "Windows rapporteert geen beschikbare microfoon of uitvoerapparaat.";return "Kies hieronder de microfoon en pc-uitvoer voor deze opname. Loopback neemt alle audio van de gekozen uitvoer mee."; }
            catch(Exception ex){return "Windows-audio niet beschikbaar: "+ex.Message;}
        }
        public static int AudioCheck() { try { foreach(var x in ListInputs()) Console.WriteLine("Microfoon | "+x.Name+(x.IsDefault?" [standaard]":"")+" | "+x.Id);foreach(var x in ListOutputs())Console.WriteLine("Uitvoer | "+x.Name+(x.IsDefault?" [standaard]":"")+" | "+x.Id);return 0; } catch(Exception e){Console.Error.WriteLine(e.Message);return 2;} }
        public static int CaptureCheck(string seconds) { string dir=Path.Combine(Path.GetTempPath(),"notula-capture-check-"+Guid.NewGuid().ToString("N")); Directory.CreateDirectory(dir); try { int duration=Math.Max(1,Math.Min(30,Int32.Parse(seconds))); var c=new WasapiCapture(dir); c.Start(); Thread.Sleep(duration*1000); c.Stop(); if(c.FullTracks.Count!=2)throw new Exception("Niet beide audiobronnen zijn vastgelegd.");foreach(string f in Directory.GetFiles(dir,"*.wav")){ValidateWav(f);Console.WriteLine(Path.GetFileName(f)+" "+new FileInfo(f).Length+" bytes · WAV OK");} return 0; } catch(Exception e){Console.Error.WriteLine(e.Message);return 3;} finally {try{Directory.Delete(dir,true);}catch{}} }
        static void ValidateWav(string path){byte[] b=File.ReadAllBytes(path);if(b.Length<44||Encoding.ASCII.GetString(b,0,4)!="RIFF"||Encoding.ASCII.GetString(b,8,4)!="WAVE"||Encoding.ASCII.GetString(b,12,4)!="fmt ")throw new InvalidDataException("Ongeldige WAV-header: "+path);int fmt=BitConverter.ToInt32(b,16);int data=20+fmt+8;if(data>b.Length||Encoding.ASCII.GetString(b,data-8,4)!="data"||BitConverter.ToInt32(b,4)!=b.Length-8||BitConverter.ToInt32(b,data-4)!=b.Length-data)throw new InvalidDataException("WAV-lengtevelden kloppen niet: "+path);}
        static List<AudioEndpoint> Enumerate(DataFlow flow) {
            var result=new List<AudioEndpoint>();IMMDeviceEnumerator en=(IMMDeviceEnumerator)new MMDeviceEnumerator();string defaultId=null;IMMDevice def=null;
            try{if(en.GetDefaultAudioEndpoint(flow,Role.Multimedia,out def)>=0){defaultId=ReadId(def);Marshal.ReleaseComObject(def);def=null;}}catch{}
            IMMDeviceCollection collection=null;
            try{Check(en.EnumAudioEndpoints(flow,1,out collection));uint count;Check(collection.GetCount(out count));for(uint i=0;i<count;i++){IMMDevice device=null;try{Check(collection.Item(i,out device));string id=ReadId(device);string name=ReadFriendlyName(device);if(String.IsNullOrWhiteSpace(name))name=flow==DataFlow.Capture?"Microfoon":"Audio-uitvoer";result.Add(new AudioEndpoint(flow==DataFlow.Capture?"Microfoon":"Uitvoer",id,name,String.Equals(id,defaultId,StringComparison.OrdinalIgnoreCase)));}finally{if(device!=null)Marshal.ReleaseComObject(device);}}}
            finally{if(collection!=null)Marshal.ReleaseComObject(collection);if(def!=null)Marshal.ReleaseComObject(def);Marshal.ReleaseComObject(en);}return result;
        }
        static string ReadId(IMMDevice device){IntPtr raw=IntPtr.Zero;Check(device.GetId(out raw));try{return Marshal.PtrToStringUni(raw);}finally{if(raw!=IntPtr.Zero)Marshal.FreeCoTaskMem(raw);}}
        static string ReadFriendlyName(IMMDevice device){IPropertyStore store=null;PropVariant value=new PropVariant();try{if(device.OpenPropertyStore(0,out store)<0)return null;PropertyKey key=new PropertyKey{FormatId=new Guid("A45C254E-DF1C-4EFD-8020-67D146A850E0"),PropertyId=14};if(store.GetValue(ref key,out value)<0||value.Type!=31)return null;return Marshal.PtrToStringUni(value.Pointer);}catch{return null;}finally{if(store!=null)Marshal.ReleaseComObject(store);PropVariantClear(ref value);}}
        static void Check(int hr) { if(hr<0) Marshal.ThrowExceptionForHR(hr); }

        sealed class CaptureStream {
            readonly DataFlow flow; readonly string root,source,endpointId; readonly Action<string,string,double> callback; Thread thread; volatile bool stopping, ready; Exception error; IAudioClient client;
            readonly object peakLock = new object();
            float peak;
            public float Peak { get { lock (peakLock) { float value = peak; peak = 0; return value; } } }
            public CaptureStream(DataFlow f,string folder,string src,string selectedId,Action<string,string,double> cb){flow=f;root=folder;source=src;endpointId=selectedId;callback=cb;}
            public void Start(){ thread=new Thread(Run); thread.IsBackground=true; thread.Name="WASAPI "+flow; thread.Start(); for(int i=0;i<200;i++){ if(thread.ThreadState==ThreadState.Stopped) throw new Exception("Audio starten mislukt ("+flow+"): "+(error==null?"capture-thread gestopt":error.Message)); if(ready)return; Thread.Sleep(50);} throw new Exception("Windows-audio reageert niet ("+flow+")."); }
            public void Stop(){stopping=true;if(thread!=null)thread.Join(5000);if(error!=null)throw new Exception("Audio opslaan mislukt ("+flow+"): "+error.Message,error);}
            void Run(){ string stage="COM initialiseren"; try { CoInitializeEx(IntPtr.Zero,0); IMMDeviceEnumerator en=(IMMDeviceEnumerator)new MMDeviceEnumerator(); IMMDevice dev; stage="geselecteerd apparaat openen";if(String.IsNullOrEmpty(endpointId))Check(en.GetDefaultAudioEndpoint(flow,Role.Multimedia,out dev));else Check(en.GetDevice(endpointId,out dev)); Guid iid=typeof(IAudioClient).GUID; IntPtr p; stage="audio-interface openen";Check(dev.Activate(ref iid,CLSCTX_ALL,IntPtr.Zero,out p)); client=(IAudioClient)Marshal.GetObjectForIUnknown(p); Marshal.Release(p); IntPtr fmt; stage="apparaatformaat lezen";Check(client.GetMixFormat(out fmt)); int formatBytes=18+Marshal.ReadInt16(fmt,16); int block=Marshal.ReadInt16(fmt,12); if(block<=0)throw new Exception("Windows gaf een ongeldig audioformaat terug.");
                    long duration=REFTIMES_PER_SEC; stage="WASAPI initialiseren";Check(client.Initialize(AUDCLNT_SHAREMODE_SHARED,(flow==DataFlow.Render?LOOPBACK:0),duration,duration,fmt,IntPtr.Zero)); Guid capIid=typeof(IAudioCaptureClient).GUID; object svc; stage="capturebuffer openen";Check(client.GetService(ref capIid,out svc)); IAudioCaptureClient capture=(IAudioCaptureClient)svc;
                    stage="opname starten";Check(client.Start()); ready=true; var timer=System.Diagnostics.Stopwatch.StartNew(); double offset=0; int index=0; WavWriter writer=NewWriter(fmt,formatBytes,index);
                    try { while(!stopping){ Thread.Sleep(10); uint packet; Check(capture.GetNextPacketSize(out packet)); while(packet>0){ IntPtr data; uint frames,flags; ulong pos,qpc; Check(capture.GetBuffer(out data,out frames,out flags,out pos,out qpc)); int bytes=checked((int)frames*block); if((flags&BUFFERFLAGS_SILENT)!=0){writer.WriteSilence(bytes);}else {
                                writer.Write(data,bytes);
                                float level = writer.Peak;
                                lock (peakLock) peak = Math.Max(peak, level);
                            } Check(capture.ReleaseBuffer(frames)); Check(capture.GetNextPacketSize(out packet)); }
                            if(timer.Elapsed.TotalSeconds>=10){writer.Dispose();callback(source,Path.Combine(root,source+"-"+index.ToString("D4")+".wav"),offset);offset+=timer.Elapsed.TotalSeconds;timer.Restart();index++;writer=NewWriter(fmt,formatBytes,index);}
                        } Check(client.Stop()); }
                    finally {writer.Dispose(); string finalPath=Path.Combine(root,source+"-"+index.ToString("D4")+".wav");if(new FileInfo(finalPath).Length>44)callback(source,finalPath,offset);Marshal.FreeCoTaskMem(fmt);}
                    Marshal.ReleaseComObject(capture); Marshal.ReleaseComObject(dev); Marshal.ReleaseComObject(en);
                } catch(Exception ex){error=new Exception(stage+": "+ex.Message,ex);} finally { if(client!=null){try{Marshal.ReleaseComObject(client);}catch{}client=null;} CoUninitialize(); }
            }
            WavWriter NewWriter(IntPtr fmt,int bytes,int index){return new WavWriter(Path.Combine(root,source+"-"+index.ToString("D4")+".wav"),fmt,bytes);}
        }
        public sealed class AudioChunkEventArgs:EventArgs { public readonly string Source,Path; public readonly double Offset; public AudioChunkEventArgs(string s,string p,double o){Source=s;Path=p;Offset=o;} }
        public sealed class AudioEndpoint { public readonly string Kind,Id,Name;public readonly bool IsDefault;internal AudioEndpoint(string kind,string id,string name,bool isDefault){Kind=kind;Id=id;Name=name;IsDefault=isDefault;}public override string ToString(){return Name+(IsDefault?"  ·  standaard":"");} }
        [StructLayout(LayoutKind.Sequential)] struct PropertyKey { public Guid FormatId;public uint PropertyId; }
        [StructLayout(LayoutKind.Explicit,Size=24)] struct PropVariant { [FieldOffset(0)] public ushort Type;[FieldOffset(8)] public IntPtr Pointer; }
        sealed class WavWriter:IDisposable {
            FileStream fs; readonly long dataStart; readonly int block;
            readonly int sampleBytes;
            readonly bool floatSamples, integerSamples;
            public WavWriter(string path,IntPtr fmt,int formatBytes){int tag=Marshal.ReadInt16(fmt,0); if(tag==-2 && formatBytes>=40)tag=Marshal.ReadInt16(fmt,24); sampleBytes=Marshal.ReadInt16(fmt,14)/8;floatSamples=tag==3;integerSamples=tag==1;fs=new FileStream(path,FileMode.Create,FileAccess.ReadWrite,FileShare.Read);block=Marshal.ReadInt16(fmt,12);var w=new BinaryWriter(fs,Encoding.ASCII,true);w.Write(Encoding.ASCII.GetBytes("RIFF"));w.Write(0);w.Write(Encoding.ASCII.GetBytes("WAVEfmt "));w.Write(formatBytes);byte[] format=new byte[formatBytes];Marshal.Copy(fmt,format,0,formatBytes);w.Write(format);w.Write(Encoding.ASCII.GetBytes("data"));w.Write(0);dataStart=fs.Position;w.Flush();}
            public float Peak { get; private set; }
            public void Write(IntPtr data,int bytes) {
                byte[] buffer = new byte[bytes];
                Marshal.Copy(data, buffer, 0, bytes);
                fs.Write(buffer, 0, buffer.Length);
                float peak = 0;
                for (int i = 0; i + sampleBytes <= bytes && sampleBytes > 0; i += sampleBytes) {
                    float sample = floatSamples && sampleBytes == 4 ? BitConverter.ToSingle(buffer, i)
                        : integerSamples && sampleBytes == 2 ? BitConverter.ToInt16(buffer, i) / 32768f
                        : integerSamples && sampleBytes == 4 ? BitConverter.ToInt32(buffer, i) / 2147483648f : 0;
                    if (!Single.IsNaN(sample)) peak = Math.Max(peak, Math.Abs(sample));
                }
                Peak = Math.Min(1, peak);
            }
            public void WriteSilence(int bytes){byte[] b=new byte[Math.Min(bytes,1024*1024)];while(bytes>0){int n=Math.Min(bytes,b.Length);fs.Write(b,0,n);bytes-=n;}}
            public void Dispose(){if(fs==null)return;long len=fs.Length-dataStart;fs.Position=4;var w=new BinaryWriter(fs,Encoding.ASCII,true);w.Write((int)(fs.Length-8));fs.Position=dataStart-4;w.Write((int)len);w.Flush();fs.Flush();fs.Dispose();fs=null;}
        }

        [DllImport("ole32.dll")] static extern int CoInitializeEx(IntPtr pv,int flags);
        [DllImport("ole32.dll")] static extern void CoUninitialize();
        [DllImport("ole32.dll")] static extern int PropVariantClear(ref PropVariant value);
        enum DataFlow { Render=0,Capture=1,All=2 } enum Role { Console=0,Multimedia=1,Communications=2 }
        [ComImport,Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumerator {}
        [ComImport,Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IMMDeviceEnumerator {
            [PreserveSig]int EnumAudioEndpoints(DataFlow flow,uint mask,out IMMDeviceCollection devices);[PreserveSig]int GetDefaultAudioEndpoint(DataFlow flow,Role role,out IMMDevice device);[PreserveSig]int GetDevice([MarshalAs(UnmanagedType.LPWStr)]string id,out IMMDevice device);[PreserveSig]int RegisterEndpointNotificationCallback(IntPtr client);[PreserveSig]int UnregisterEndpointNotificationCallback(IntPtr client);
        }
        [ComImport,Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IMMDeviceCollection { [PreserveSig]int GetCount(out uint count);[PreserveSig]int Item(uint index,out IMMDevice device); }
        [ComImport,Guid("D666063F-1587-4E43-81F1-B948E807363F"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IMMDevice {
            [PreserveSig]int Activate(ref Guid iid,int ctx,IntPtr activation,out IntPtr result);[PreserveSig]int OpenPropertyStore(int access,out IPropertyStore store);[PreserveSig]int GetId(out IntPtr id);[PreserveSig]int GetState(out uint state);
        }
        [ComImport,Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IPropertyStore { [PreserveSig]int GetCount(out uint count);[PreserveSig]int GetAt(uint index,out PropertyKey key);[PreserveSig]int GetValue(ref PropertyKey key,out PropVariant value);[PreserveSig]int SetValue(ref PropertyKey key,ref PropVariant value);[PreserveSig]int Commit(); }
        [ComImport,Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IAudioClient {
            [PreserveSig]int Initialize(int mode,int flags,long duration,long periodicity,IntPtr format,IntPtr session);[PreserveSig]int GetBufferSize(out uint frames);[PreserveSig]int GetStreamLatency(out long latency);[PreserveSig]int GetCurrentPadding(out uint padding);[PreserveSig]int IsFormatSupported(int mode,IntPtr format,out IntPtr closest);[PreserveSig]int GetMixFormat(out IntPtr format);[PreserveSig]int GetDevicePeriod(out long defaultPeriod,out long minimumPeriod);[PreserveSig]int Start();[PreserveSig]int Stop();[PreserveSig]int Reset();[PreserveSig]int SetEventHandle(IntPtr handle);[PreserveSig]int GetService(ref Guid iid,[MarshalAs(UnmanagedType.IUnknown)]out object service);
        }
        [ComImport,Guid("C8ADBD64-E71E-48A0-A4DE-185C395CD317"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IAudioCaptureClient {
            [PreserveSig]int GetBuffer(out IntPtr data,out uint frames,out uint flags,out ulong devicePosition,out ulong qpcPosition);[PreserveSig]int ReleaseBuffer(uint frames);[PreserveSig]int GetNextPacketSize(out uint frames);
        }
    }
}
