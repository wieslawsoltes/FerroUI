#nullable enable
using System;
using System.Collections.Generic;

namespace Avalonia.Utilities
{
    /// <summary>A value that may come later and tells so at once, on the thread that gives it.</summary>
    public partial struct SynchronousCompletionAsyncResult<T>
    {
        private readonly SynchronousCompletionAsyncResultSource<T>? _source;
        private readonly T? _result;
        private readonly bool _isValid;

        internal SynchronousCompletionAsyncResult(SynchronousCompletionAsyncResultSource<T> source) => (_source, _isValid) = (source, true);
        public SynchronousCompletionAsyncResult(T result) => (_result, _isValid) = (result, true);

        private readonly void Validate() { if (!_isValid) throw new InvalidOperationException("Invalid SynchronousCompletionAsyncResult"); }

        public readonly bool IsCompleted { get { Validate(); return _source == null || _source.IsCompleted; } }
        public readonly T GetResult() { Validate(); return _source == null ? _result! : _source.Result; }
        public readonly void OnCompleted(Action continuation)
        {
            Validate();
            if (_source == null) continuation();
            else _source.OnCompleted(continuation);
        }

        public readonly SynchronousCompletionAsyncResult<T> GetAwaiter() => this;
        public readonly bool Equals(SynchronousCompletionAsyncResult<T> other)
            => ReferenceEquals(_source, other._source) && _isValid == other._isValid && EqualityComparer<T?>.Default.Equals(_result, other._result);
        public override readonly bool Equals(object? obj) => obj is SynchronousCompletionAsyncResult<T> other && Equals(other);
        public override readonly int GetHashCode() => HashCode.Combine(_source, _result, _isValid);
        public override readonly string ToString() => _result?.ToString() ?? string.Empty;
        public static bool operator ==(SynchronousCompletionAsyncResult<T> left, SynchronousCompletionAsyncResult<T> right) => left.Equals(right);
        public static bool operator !=(SynchronousCompletionAsyncResult<T> left, SynchronousCompletionAsyncResult<T> right) => !left.Equals(right);
    }

    public partial class SynchronousCompletionAsyncResultSource<T>
    {
        public SynchronousCompletionAsyncResultSource() { }

        private T? _result;
        private List<Action>? _continuations;

        public bool IsCompleted { get; private set; }
        public T Result => IsCompleted ? _result! : throw new InvalidOperationException("Asynchronous operation is not yet completed");
        public SynchronousCompletionAsyncResult<T> AsyncResult => new(this);

        public void OnCompleted(Action continuation)
        {
            if (IsCompleted) continuation();
            else (_continuations ??= new()).Add(continuation);
        }

        public void TrySetResult(T result) { if (!IsCompleted) SetResult(result); }

        public void SetResult(T result)
        {
            if (IsCompleted) throw new InvalidOperationException("Asynchronous operation is already completed");
            (_result, IsCompleted) = (result, true);
            if (_continuations is not { } waiting) return;
            _continuations = null;
            foreach (var continuation in waiting) continuation();
        }
    }
}
