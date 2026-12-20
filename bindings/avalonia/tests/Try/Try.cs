using Avalonia.Headless; using System; using Avalonia; using Avalonia.Controls; using Avalonia.Data; using Avalonia.Markup.Xaml;
AppBuilder.Configure<Application>().UseHeadless(new Avalonia.Headless.AvaloniaHeadlessPlatformOptions()).SetupWithoutStarting();
var s = new Slider { Width = 400, Value = 500 }; s.Minimum = 0; s.Maximum = 1000; Console.WriteLine($"slider {s.Value}");
var t = new TextBlock(); t.Inlines!.Add("Hello"); Console.WriteLine($"text '{t.Text}' inlines {t.Inlines.Count}");
var c = new Control(); c.SetValue(Own.AttachedBindingProperty, new Binding("x")); Console.WriteLine($"generic {c.GetValue(Own.AttachedBindingProperty) != null}");
c = new Control(); c.SetValue((AvaloniaProperty)Own.AttachedBindingProperty, (object)new Binding("x")); Console.WriteLine($"untyped {c.GetValue(Own.AttachedBindingProperty) != null}");
class Own : Control { public static readonly AttachedProperty<BindingBase?> AttachedBindingProperty = AvaloniaProperty.RegisterAttached<Own, Control, BindingBase?>("AttachedBinding"); }
