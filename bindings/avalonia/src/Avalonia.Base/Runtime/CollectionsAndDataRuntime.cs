#nullable enable
using System.Reflection;
using Avalonia.Data.Converters;

namespace Avalonia.Controls
{
    public partial class Classes
    {
        internal StyledElement? Owner { get; set; }

        public override void Add(string name)
        {
            if (string.IsNullOrEmpty(name) || Contains(name)) return;
            base.Add(name);
            SyncNative(name, add: true);
        }

        public override void AddRange(IEnumerable<string> names)
        {
            foreach (var n in names) Add(n);
        }

        public override bool Remove(string name)
        {
            var removed = base.Remove(name);
            if (removed) SyncNative(name, add: false);
            return removed;
        }

        public override void Clear()
        {
            var existing = this.ToList();
            base.Clear();
            foreach (var name in existing) SyncNative(name, add: false);
        }

        public static Classes Parse(string s)
        {
            if (string.IsNullOrWhiteSpace(s)) return new Classes();
            return new Classes(s.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries));
        }

        public void Replace(IList<string> source)
        {
            if (source is null) throw new ArgumentNullException(nameof(source));
            var toRemove = new List<string>();
            for (int i = 0; i < Count; i++)
            {
                var c = this[i];
                if (!c.StartsWith(':') && !source.Contains(c))
                    toRemove.Add(c);
            }
            foreach (var r in toRemove) Remove(r);
            foreach (var a in source) Add(a);
        }

        void IPseudoClasses.Add(string name) => Add(name);
        bool IPseudoClasses.Remove(string name) => Remove(name);

        /// <summary>FerroUI has given the element a pseudo class, or taken one away.</summary>
        internal void Adopt(string name, bool has)
        {
            if (Contains(name) == has) return;
            if (has) base.Add(name);
            else base.Remove(name);
        }

        private void SyncNative(string name, bool add)
        {
            var h = Owner?.FerroHandle ?? 0;
            if (h == 0 || !FerroNative.IsAvailable) return;
            if (name.StartsWith(':')) FerroNative.SetPseudoClass(h, name, add);
            else if (add) FerroNative.AddStyleClass(h, name);
            else FerroNative.RemoveStyleClass(h, name);
        }
    }
}
