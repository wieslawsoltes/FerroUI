using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Windows.Input;

namespace Contacts;

/// <summary>What tells the views of its changes.</summary>
public abstract class Observed : INotifyPropertyChanged
{
    public event PropertyChangedEventHandler? PropertyChanged;

    protected bool Set<T>(ref T field, T value, [CallerMemberName] string? name = null)
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return false;
        field = value;
        Changed(name);
        return true;
    }

    protected void Changed(string? name) => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
}

/// <summary>A command that calls a method.</summary>
public sealed class Command(Action run, Func<bool>? canRun = null) : ICommand
{
    public event EventHandler? CanExecuteChanged;

    public bool CanExecute(object? parameter) => canRun?.Invoke() ?? true;

    public void Execute(object? parameter) => run();

    public void Changed() => CanExecuteChanged?.Invoke(this, EventArgs.Empty);
}

/// <summary>A person with the ways to reach them.</summary>
public sealed class Contact : Observed
{
    private string _name = "", _mail = "", _phone = "";
    private bool _isFavorite;

    public string Name { get => _name; set => Set(ref _name, value); }

    public string Mail { get => _mail; set => Set(ref _mail, value); }

    public string Phone { get => _phone; set => Set(ref _phone, value); }

    public bool IsFavorite { get => _isFavorite; set => Set(ref _isFavorite, value); }
}

/// <summary>All contacts, those a search shows, and the one that is edited.</summary>
public sealed class ContactBook : Observed
{
    private readonly List<Contact> _all =
    [
        .. Enumerable.Range(1, 200).Select(static number => new Contact { Name = $"Person {number:000}", Mail = $"person{number}@example.com", Phone = $"555-{number:0000}", IsFavorite = number % 7 == 0 }),
    ];
    private string _search = "";
    private Contact? _selected;

    public ContactBook()
    {
        Remove = new Command(() => { if (Selected is { } selected) { _all.Remove(selected); Find(); } }, () => Selected is not null);
        Find();
        Selected = Shown[0];
    }

    public ObservableCollection<Contact> Shown { get; } = [];

    public Command Remove { get; }

    public string Search { get => _search; set { if (Set(ref _search, value)) Find(); } }

    public Contact? Selected { get => _selected; set { if (Set(ref _selected, value)) Remove.Changed(); } }

    public string Status => $"{Shown.Count} of {_all.Count} contacts";

    public void Add(Contact contact)
    {
        _all.Insert(0, contact);
        Search = "";
        Find();
        Selected = contact;
    }

    private void Find()
    {
        Shown.Clear();
        foreach (var contact in _all.Where(contact => contact.Name.Contains(Search, StringComparison.OrdinalIgnoreCase))) Shown.Add(contact);
        Changed(nameof(Status));
    }
}
