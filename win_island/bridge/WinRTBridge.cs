using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using System.Threading;
using Windows.Foundation;
using Windows.Media.Control;
using Windows.Storage.Streams;
using Windows.UI.Notifications;
using Windows.UI.Notifications.Management;

namespace WinIslandBridge
{
    public static class NativeBridge
    {
        private static readonly object LockObj = new object();
        private static GlobalSystemMediaTransportControlsSessionManager _sessionManager;
        private static string _preferredAppId = "";
        private static string _lastThumbKey = "";
        private static byte[] _lastThumbBytes = new byte[0];

        private static T RunMta<T>(Func<T> fn, int timeoutMs = 4000)
        {
            if (Thread.CurrentThread.GetApartmentState() == ApartmentState.MTA)
                return fn();
            T result = default(T);
            Exception err = null;
            var t = new Thread(() =>
            {
                try { result = fn(); }
                catch (Exception ex) { err = ex; }
            });
            t.IsBackground = true;
            t.SetApartmentState(ApartmentState.MTA);
            t.Start();
            if (!t.Join(timeoutMs))
                throw new TimeoutException("WinRT MTA call timed out");
            if (err != null)
                throw err;
            return result;
        }

        private static T AwaitOp<T>(IAsyncOperation<T> op, int timeoutMs = 2500)
        {
            var done = new ManualResetEventSlim(false);
            op.Completed = (info, status) => done.Set();
            if (op.Status == AsyncStatus.Started)
                done.Wait(timeoutMs);
            if (op.Status == AsyncStatus.Completed)
                return op.GetResults();
            throw new TimeoutException("WinRT op status: " + op.Status);
        }

        private static uint AwaitLoad(DataReaderLoadOperation op, int timeoutMs = 2500)
        {
            var done = new ManualResetEventSlim(false);
            op.Completed = (info, status) => done.Set();
            if (op.Status == AsyncStatus.Started)
                done.Wait(timeoutMs);
            if (op.Status == AsyncStatus.Completed)
                return op.GetResults();
            return 0;
        }

        private static GlobalSystemMediaTransportControlsSessionManager GetManager()
        {
            if (_sessionManager != null) return _sessionManager;
            lock (LockObj)
            {
                if (_sessionManager == null)
                    _sessionManager = AwaitOp(GlobalSystemMediaTransportControlsSessionManager.RequestAsync());
                return _sessionManager;
            }
        }

        private static GlobalSystemMediaTransportControlsSession PickBestSession(
            out IReadOnlyList<GlobalSystemMediaTransportControlsSession> allSessions)
        {
            allSessions = null;
            try
            {
                var mgr = GetManager();
                allSessions = mgr.GetSessions();
                if (!string.IsNullOrEmpty(_preferredAppId) && allSessions != null)
                {
                    foreach (var s in allSessions)
                    {
                        if (string.Equals(s.SourceAppUserModelId, _preferredAppId, StringComparison.OrdinalIgnoreCase))
                            return s;
                    }
                    _preferredAppId = "";
                }

                var cur = mgr.GetCurrentSession();
                if (cur != null)
                {
                    var pb = cur.GetPlaybackInfo();
                    if (pb != null && pb.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing)
                        return cur;
                }
                if (allSessions != null)
                {
                    foreach (var s in allSessions)
                    {
                        try
                        {
                            var pb = s.GetPlaybackInfo();
                            if (pb != null && pb.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing)
                                return s;
                        }
                        catch { }
                    }
                    if (cur != null)
                    {
                        var cpb = cur.GetPlaybackInfo();
                        if (cpb != null && cpb.PlaybackStatus != GlobalSystemMediaTransportControlsSessionPlaybackStatus.Closed)
                            return cur;
                    }
                    foreach (var s in allSessions)
                    {
                        try
                        {
                            var pb = s.GetPlaybackInfo();
                            if (pb != null && pb.PlaybackStatus != GlobalSystemMediaTransportControlsSessionPlaybackStatus.Closed)
                                return s;
                        }
                        catch { }
                    }
                }
                return null;
            }
            catch
            {
                _sessionManager = null;
                return null;
            }
        }

        private static string CleanAppName(string appId)
        {
            if (string.IsNullOrWhiteSpace(appId)) return "Media";
            string s = appId.Trim();
            int bang = s.IndexOf('!');
            if (bang > 0) s = s.Substring(0, bang);
            if (s.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
                s = s.Substring(0, s.Length - 4);
            int dot = s.LastIndexOf('.');
            if (dot >= 0 && dot < s.Length - 1)
                s = s.Substring(dot + 1);
            int us = s.IndexOf('_');
            if (us > 0)
            {
                string tail = s.Substring(us + 1);
                if (tail.Length >= 10 && tail.Length <= 15)
                    s = s.Substring(0, us);
            }
            if (s.Equals("msedge", StringComparison.OrdinalIgnoreCase)) return "Edge";
            if (s.Equals("chrome", StringComparison.OrdinalIgnoreCase)) return "Chrome";
            if (s.Equals("brave", StringComparison.OrdinalIgnoreCase)) return "Brave";
            if (s.Equals("firefox", StringComparison.OrdinalIgnoreCase)) return "Firefox";
            if (s.IndexOf("Spotify", StringComparison.OrdinalIgnoreCase) >= 0) return "Spotify";
            if (s.IndexOf("AppleMusic", StringComparison.OrdinalIgnoreCase) >= 0) return "Apple Music";
            if (s.Equals("Music", StringComparison.OrdinalIgnoreCase) || s.Equals("ZuneMusic", StringComparison.OrdinalIgnoreCase)) return "Media Player";
            if (s.Equals("ZuneVideo", StringComparison.OrdinalIgnoreCase)) return "Movies & TV";
            if (s.Equals("TelegramDesktop", StringComparison.OrdinalIgnoreCase)) return "Telegram";
            return s;
        }

        private static string JsonEsc(string val)
        {
            if (val == null) return "null";
            var sb = new StringBuilder(val.Length + 8);
            sb.Append('"');
            foreach (char c in val)
            {
                switch (c)
                {
                    case '"': sb.Append("\\\""); break;
                    case '\\': sb.Append("\\\\"); break;
                    case '\b': sb.Append("\\b"); break;
                    case '\f': sb.Append("\\f"); break;
                    case '\n': sb.Append("\\n"); break;
                    case '\r': sb.Append("\\r"); break;
                    case '\t': sb.Append("\\t"); break;
                    default:
                        if (c < ' ')
                            sb.AppendFormat("\\u{0:X4}", (int)c);
                        else
                            sb.Append(c);
                        break;
                }
            }
            sb.Append('"');
            return sb.ToString();
        }

        public static void SelectSessionByAppId(string appId)
        {
            _preferredAppId = appId ?? "";
        }

        public static string GetMediaSnapshot()
        {
            try
            {
                return RunMta(() => GetMediaSnapshotCore());
            }
            catch
            {
                return "{\"active\":false,\"sessions\":[]}";
            }
        }

        private static string GetMediaSnapshotCore()
        {
            try
            {
                IReadOnlyList<GlobalSystemMediaTransportControlsSession> all;
                var session = PickBestSession(out all);
                if (session == null)
                    return "{\"active\":false,\"sessions\":[]}";

                var props = AwaitOp(session.TryGetMediaPropertiesAsync(), 1500);
                var pb = session.GetPlaybackInfo();
                var tl = session.GetTimelineProperties();

                string title = props != null ? (props.Title ?? "") : "";
                string artist = props != null ? (props.Artist ?? "") : "";
                string album = props != null ? (props.AlbumTitle ?? "") : "";
                string appRaw = session.SourceAppUserModelId ?? "";
                string appName = CleanAppName(appRaw);
                string status = pb != null ? pb.PlaybackStatus.ToString() : "Closed";
                if (status == "Closed" || (status == "Stopped" && string.IsNullOrWhiteSpace(title)))
                    return "{\"active\":false,\"sessions\":[]}";

                double startSec = tl != null ? tl.StartTime.TotalSeconds : 0.0;
                double endSec = tl != null ? tl.EndTime.TotalSeconds : 0.0;
                double posSec = tl != null ? tl.Position.TotalSeconds : 0.0;
                long updatedMs = tl != null ? tl.LastUpdatedTime.ToUnixTimeMilliseconds() : 0;

                bool canPlay = false, canPause = false, canNext = false, canPrev = false, canSeek = false;
                if (pb != null && pb.Controls != null)
                {
                    canPlay = pb.Controls.IsPlayEnabled;
                    canPause = pb.Controls.IsPauseEnabled;
                    canNext = pb.Controls.IsNextEnabled;
                    canPrev = pb.Controls.IsPreviousEnabled;
                    canSeek = pb.Controls.IsPlaybackPositionEnabled;
                }

                string thumbKey = appRaw + "|" + title + "|" + artist + "|" + album;
                bool hasThumb = props != null && props.Thumbnail != null;

                if (hasThumb && thumbKey != _lastThumbKey)
                {
                    try
                    {
                        using (var stream = AwaitOp(props.Thumbnail.OpenReadAsync(), 1500))
                        {
                            uint size = (uint)Math.Min(stream.Size, 4 * 1024 * 1024);
                            if (size > 0)
                            {
                                using (var reader = new DataReader(stream.GetInputStreamAt(0)))
                                {
                                    uint loaded = AwaitLoad(reader.LoadAsync(size), 1500);
                                    byte[] bytes = new byte[loaded];
                                    reader.ReadBytes(bytes);
                                    _lastThumbBytes = bytes;
                                    _lastThumbKey = thumbKey;
                                }
                            }
                            else
                            {
                                _lastThumbBytes = new byte[0];
                                _lastThumbKey = thumbKey;
                            }
                        }
                    }
                    catch
                    {
                        _lastThumbBytes = new byte[0];
                        _lastThumbKey = thumbKey;
                    }
                }
                else if (!hasThumb)
                {
                    _lastThumbBytes = new byte[0];
                    _lastThumbKey = thumbKey;
                }

                var ic = CultureInfo.InvariantCulture;
                var sb = new StringBuilder(768);
                sb.Append("{");
                sb.Append("\"active\":true,");
                sb.Append("\"app\":").Append(JsonEsc(appName)).Append(",");
                sb.Append("\"appId\":").Append(JsonEsc(appRaw)).Append(",");
                sb.Append("\"title\":").Append(JsonEsc(title)).Append(",");
                sb.Append("\"artist\":").Append(JsonEsc(artist)).Append(",");
                sb.Append("\"album\":").Append(JsonEsc(album)).Append(",");
                sb.Append("\"status\":").Append(JsonEsc(status)).Append(",");
                sb.Append("\"startSec\":").Append(startSec.ToString("F3", ic)).Append(",");
                sb.Append("\"endSec\":").Append(endSec.ToString("F3", ic)).Append(",");
                sb.Append("\"posSec\":").Append(posSec.ToString("F3", ic)).Append(",");
                sb.Append("\"updatedMs\":").Append(updatedMs.ToString(ic)).Append(",");
                sb.Append("\"canPlay\":").Append(canPlay ? "true" : "false").Append(",");
                sb.Append("\"canPause\":").Append(canPause ? "true" : "false").Append(",");
                sb.Append("\"canNext\":").Append(canNext ? "true" : "false").Append(",");
                sb.Append("\"canPrev\":").Append(canPrev ? "true" : "false").Append(",");
                sb.Append("\"canSeek\":").Append(canSeek ? "true" : "false").Append(",");
                sb.Append("\"thumbKey\":").Append(JsonEsc(thumbKey)).Append(",");
                sb.Append("\"thumbLen\":").Append(_lastThumbBytes.Length.ToString(ic)).Append(",");
                sb.Append("\"sessions\":[");
                if (all != null)
                {
                    bool firstSess = true;
                    foreach (var s in all)
                    {
                        try
                        {
                            string sId = s.SourceAppUserModelId ?? "";
                            string sApp = CleanAppName(sId);
                            var spb = s.GetPlaybackInfo();
                            string sStatus = spb != null ? spb.PlaybackStatus.ToString() : "Closed";
                            if (!firstSess) sb.Append(",");
                            firstSess = false;
                            sb.Append("{");
                            sb.Append("\"app\":").Append(JsonEsc(sApp)).Append(",");
                            sb.Append("\"appId\":").Append(JsonEsc(sId)).Append(",");
                            sb.Append("\"status\":").Append(JsonEsc(sStatus));
                            sb.Append("}");
                        }
                        catch { }
                    }
                }
                sb.Append("]}");
                return sb.ToString();
            }
            catch
            {
                return "{\"active\":false,\"sessions\":[]}";
            }
        }

        public static byte[] GetCachedThumbnail()
        {
            return _lastThumbBytes ?? new byte[0];
        }

        public static bool TogglePlayPause()
        {
            try
            {
                return RunMta(() =>
                {
                    IReadOnlyList<GlobalSystemMediaTransportControlsSession> all;
                    var session = PickBestSession(out all);
                    if (session == null) return false;
                    if (AwaitOp(session.TryTogglePlayPauseAsync(), 1500))
                        return true;
                    var pb = session.GetPlaybackInfo();
                    if (pb != null && pb.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing)
                        return AwaitOp(session.TryPauseAsync(), 1500);
                    return AwaitOp(session.TryPlayAsync(), 1500);
                }, 2000);
            }
            catch { return false; }
        }

        public static bool NextTrack()
        {
            try
            {
                return RunMta(() =>
                {
                    IReadOnlyList<GlobalSystemMediaTransportControlsSession> all;
                    var session = PickBestSession(out all);
                    if (session == null) return false;
                    return AwaitOp(session.TrySkipNextAsync(), 1500);
                }, 2000);
            }
            catch { return false; }
        }

        public static bool PrevTrack()
        {
            try
            {
                return RunMta(() =>
                {
                    IReadOnlyList<GlobalSystemMediaTransportControlsSession> all;
                    var session = PickBestSession(out all);
                    if (session == null) return false;
                    return AwaitOp(session.TrySkipPreviousAsync(), 1500);
                }, 2000);
            }
            catch { return false; }
        }

        public static bool SeekSeconds(double seconds)
        {
            try
            {
                return RunMta(() =>
                {
                    IReadOnlyList<GlobalSystemMediaTransportControlsSession> all;
                    var session = PickBestSession(out all);
                    if (session == null) return false;
                    long ticks = (long)(Math.Max(0.0, seconds) * 10000000.0);
                    return AwaitOp(session.TryChangePlaybackPositionAsync(ticks), 1500);
                }, 2000);
            }
            catch { return false; }
        }

        public static string GetNotificationsSnapshot()
        {
            try
            {
                return RunMta(() => GetNotificationsSnapshotCore(), 8000);
            }
            catch (Exception ex)
            {
                return "{\"access\":\"Error\",\"error\":" + JsonEsc(ex.Message) + ",\"items\":[]}";
            }
        }

        private static string GetNotificationsSnapshotCore()
        {
            try
            {
                var listener = UserNotificationListener.Current;
                var status = listener.GetAccessStatus();
                if (status == UserNotificationListenerAccessStatus.Unspecified)
                    status = AwaitOp(listener.RequestAccessAsync(), 3500);

                if (status != UserNotificationListenerAccessStatus.Allowed)
                    return "{\"access\":" + JsonEsc(status.ToString()) + ",\"items\":[]}";

                var list = AwaitOp(listener.GetNotificationsAsync(NotificationKinds.Toast), 6500);
                var sb = new StringBuilder(1024);
                sb.Append("{\"access\":\"Allowed\",\"items\":[");
                bool first = true;
                int startIdx = Math.Max(0, list.Count - 20);
                for (int i = startIdx; i < list.Count; i++)
                {
                    var n = list[i];
                    string appName = "System";
                    try
                    {
                        if (n.AppInfo != null && n.AppInfo.DisplayInfo != null && !string.IsNullOrEmpty(n.AppInfo.DisplayInfo.DisplayName))
                            appName = n.AppInfo.DisplayInfo.DisplayName;
                    }
                    catch { }

                    string title = "";
                    string body = "";
                    try
                    {
                        var binding = n.Notification.Visual.GetBinding(KnownNotificationBindings.ToastGeneric);
                        if (binding != null)
                        {
                            var elems = binding.GetTextElements();
                            var parts = new List<string>();
                            foreach (var el in elems)
                            {
                                if (!string.IsNullOrWhiteSpace(el.Text))
                                    parts.Add(el.Text.Trim());
                            }
                            if (parts.Count > 0) title = parts[0];
                            if (parts.Count > 1)
                            {
                                parts.RemoveAt(0);
                                body = string.Join(" — ", parts);
                            }
                        }
                    }
                    catch { }

                    long tsMs = 0;
                    try { tsMs = n.CreationTime.ToUnixTimeMilliseconds(); } catch { }

                    if (!first) sb.Append(",");
                    first = false;
                    sb.Append("{");
                    sb.Append("\"id\":").Append(n.Id.ToString(CultureInfo.InvariantCulture)).Append(",");
                    sb.Append("\"app\":").Append(JsonEsc(appName)).Append(",");
                    sb.Append("\"title\":").Append(JsonEsc(title)).Append(",");
                    sb.Append("\"body\":").Append(JsonEsc(body)).Append(",");
                    sb.Append("\"ts\":").Append(tsMs.ToString(CultureInfo.InvariantCulture));
                    sb.Append("}");
                }
                sb.Append("]}");
                return sb.ToString();
            }
            catch (Exception ex)
            {
                return "{\"access\":\"Error\",\"error\":" + JsonEsc(ex.Message) + ",\"items\":[]}";
            }
        }

        public static void RemoveNotification(uint id)
        {
            try
            {
                UserNotificationListener.Current.RemoveNotification(id);
            }
            catch { }
        }
    }
}
