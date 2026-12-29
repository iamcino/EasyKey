// A window of WinUI 3 around one web page, as many new Windows apps are made.
// Takes the folder of the page and a name for the profile in it.
using System;
using System.IO;
using System.Threading;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Web.WebView2.Core;

static class Program
{
    [STAThread]
    static void Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        Application.Start(_ =>
        {
            var queue = DispatcherQueue.GetForCurrentThread();
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(queue));
            new App(args[0], args[1]);
        });
    }
}

class App(string folder, string profile) : Application
{
    Window? window;

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var view = new WebView2();
        window = new Window { Title = "starting", Content = view };
        window.Activate();
        var environment = await CoreWebView2Environment.CreateWithOptionsAsync(
            null, Path.Combine(folder, profile), new CoreWebView2EnvironmentOptions());
        await view.EnsureCoreWebView2Async(environment);
        view.CoreWebView2.DocumentTitleChanged += (page, _) => window.Title = page.DocumentTitle;
        view.CoreWebView2.NavigationCompleted += (_, _) => view.Focus(FocusState.Programmatic);
        view.CoreWebView2.Navigate(new Uri(Path.Combine(folder, "form.html")).AbsoluteUri);
    }
}
