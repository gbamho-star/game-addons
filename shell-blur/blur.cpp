// Blur for the Windows 11 Start menu and taskbar. Game Addons asks Windows' own
// XAML diagnostics to load this file into the process that draws them. It only
// swaps the background brush and puts the original back when it is turned off.
#define NOMINMAX
#include <windows.h>
#include <unknwn.h>
#include <ocidl.h>
#include <xamlom.h>
#include <d2d1_1.h>
#include <d2d1effects.h>
#include <windows.graphics.effects.interop.h>
#undef GetCurrentTime
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Graphics.Effects.h>
#include <winrt/Windows.UI.h>
#include <winrt/Windows.UI.Composition.h>
#include <winrt/Windows.UI.Xaml.h>
#include <winrt/Windows.UI.Xaml.Controls.h>
#include <winrt/Windows.UI.Xaml.Hosting.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <winrt/Windows.UI.Xaml.Shapes.h>
#include <algorithm>
#include <cwchar>
#include <map>
#include <mutex>
#include <string>
#include <vector>
namespace wux = winrt::Windows::UI::Xaml;

// {5B0C3C0E-6D0B-4F57-9E53-6B8F2B1C7A41}
static constexpr GUID CLSID_Blur{0x5b0c3c0e, 0x6d0b, 0x4f57, {0x9e, 0x53, 0x6b, 0x8f, 0x2b, 0x1c, 0x7a, 0x41}};

enum class Mode { Off, Start, Taskbar };
struct Options {
    Mode mode = Mode::Off;
    double tint = 0.3;
    bool dark = true;
    std::wstring log;
};
// "<off|start|taskbar>|<tint 0-100>|<dark 0/1>|<log file>"
static Options parse(std::wstring_view text) {
    Options o;
    size_t part = 0;
    while (true) {
        auto end = text.find(L'|');
        std::wstring value(text.substr(0, end));
        if (part == 0) o.mode = value == L"start" ? Mode::Start : value == L"taskbar" ? Mode::Taskbar : Mode::Off;
        if (part == 1) o.tint = std::min(100, std::max(0, _wtoi(value.c_str()))) / 100.;
        if (part == 2) o.dark = value != L"0";
        if (part == 3) o.log = value;
        if (end == std::wstring_view::npos) return o;
        text.remove_prefix(end + 1);
        ++part;
    }
}
static std::mutex g_log;
static void log(const Options& o, const std::wstring& line) {
    if (o.log.empty()) return;
    std::scoped_lock lock(g_log);
    HANDLE f = CreateFileW(o.log.c_str(), FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr, OPEN_ALWAYS, 0, nullptr);
    if (f == INVALID_HANDLE_VALUE) return;
    std::string out = winrt::to_string(line) + "\n";
    DWORD n;
    WriteFile(f, out.data(), static_cast<DWORD>(out.size()), &n, nullptr);
    CloseHandle(f);
}

namespace wuc = winrt::Windows::UI::Composition;
namespace wge = winrt::Windows::Graphics::Effects;
namespace wf = winrt::Windows::Foundation;
// One Direct2D effect described the way the compositor wants it.
struct Effect : winrt::implements<Effect, wge::IGraphicsEffect, wge::IGraphicsEffectSource, ABI::Windows::Graphics::Effects::IGraphicsEffectD2D1Interop> {
    Effect(GUID id, std::vector<wf::IInspectable> values, std::vector<wge::IGraphicsEffectSource> inputs)
        : id(id), values(std::move(values)), inputs(std::move(inputs)) {}
    winrt::hstring Name() { return name; }
    void Name(winrt::hstring const& value) { name = value; }
    HRESULT STDMETHODCALLTYPE GetEffectId(GUID* out) noexcept override {
        *out = id;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetNamedPropertyMapping(LPCWSTR, UINT*, ABI::Windows::Graphics::Effects::GRAPHICS_EFFECT_PROPERTY_MAPPING*) noexcept override {
        return E_INVALIDARG;
    }
    HRESULT STDMETHODCALLTYPE GetPropertyCount(UINT* count) noexcept override {
        *count = static_cast<UINT>(values.size());
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetProperty(UINT index, ABI::Windows::Foundation::IPropertyValue** out) noexcept override {
        if (index >= values.size()) return E_BOUNDS;
        return reinterpret_cast<::IUnknown*>(winrt::get_abi(values[index]))->QueryInterface(winrt::guid_of<wf::IPropertyValue>(), reinterpret_cast<void**>(out));
    }
    HRESULT STDMETHODCALLTYPE GetSource(UINT index, ABI::Windows::Graphics::Effects::IGraphicsEffectSource** out) noexcept override {
        if (index >= inputs.size()) return E_BOUNDS;
        winrt::copy_to_abi(inputs[index], *reinterpret_cast<void**>(out));
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetSourceCount(UINT* count) noexcept override {
        *count = static_cast<UINT>(inputs.size());
        return S_OK;
    }
    GUID id;
    std::vector<wf::IInspectable> values;
    std::vector<wge::IGraphicsEffectSource> inputs;
    winrt::hstring name;
};
// Windows' own acrylic turns into a plain colour whenever its window is not the
// active one, which the taskbar never is. This one always blurs.
struct BlurBrush : wux::Media::XamlCompositionBrushBaseT<BlurBrush> {
    BlurBrush(wuc::Compositor compositor, float tint, float shade) : compositor(std::move(compositor)), tint(tint), shade(shade) {}
    // An error that leaves this function could close Explorer.
    void OnConnected() noexcept {
        try {
            connect();
        } catch (...) {
        }
    }
    void connect() {
        if (CompositionBrush()) return;
        using PV = wf::PropertyValue;
        auto blur = winrt::make<Effect>(CLSID_D2D1GaussianBlur,
            std::vector<wf::IInspectable>{PV::CreateSingle(24.f), PV::CreateUInt32(D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED), PV::CreateUInt32(D2D1_BORDER_MODE_HARD)},
            std::vector<wge::IGraphicsEffectSource>{wuc::CompositionEffectSourceParameter(L"backdrop")});
        auto color = winrt::make<Effect>(CLSID_D2D1Flood,
            std::vector<wf::IInspectable>{PV::CreateSingleArray({shade, shade, shade, tint})},
            std::vector<wge::IGraphicsEffectSource>{});
        auto both = winrt::make<Effect>(CLSID_D2D1Composite,
            std::vector<wf::IInspectable>{PV::CreateUInt32(D2D1_COMPOSITE_MODE_SOURCE_OVER)},
            std::vector<wge::IGraphicsEffectSource>{blur.as<wge::IGraphicsEffectSource>(), color.as<wge::IGraphicsEffectSource>()});
        auto brush = compositor.CreateEffectFactory(both.as<wge::IGraphicsEffect>()).CreateBrush();
        brush.SetSourceParameter(L"backdrop", compositor.CreateBackdropBrush());
        CompositionBrush(brush);
    }
    void OnDisconnected() {
        if (auto brush = CompositionBrush()) {
            brush.Close();
            CompositionBrush(nullptr);
        }
    }
    wuc::Compositor compositor;
    float tint, shade;
};

struct Watcher;
// Only the newest one is active. Never freed, the process may be ending.
static std::mutex g_lock;
static winrt::com_ptr<Watcher>& current() {
    static auto* p = new winrt::com_ptr<Watcher>();
    return *p;
}
// The brushes Windows used. Touched on the UI thread only.
static std::map<InstanceHandle, wux::Media::Brush>& originals() {
    static auto* p = new std::map<InstanceHandle, wux::Media::Brush>();
    return *p;
}
static bool on_taskbar(wux::DependencyObject item) {
    for (int i = 0; item && i < 6; ++i) {
        if (winrt::get_class_name(item) == L"Taskbar.TaskbarBackground") return true;
        item = wux::Media::VisualTreeHelper::GetParent(item);
    }
    return false;
}

struct Watcher : winrt::implements<Watcher, IObjectWithSite, IVisualTreeServiceCallback2, winrt::non_agile> {
    HRESULT STDMETHODCALLTYPE SetSite(IUnknown* site) noexcept override {
        try {
            if (tree) tree->UnadviseVisualTreeChange(this);
            tree = nullptr;
            diagnostics = nullptr;
            if (!site) return S_OK;
            winrt::check_hresult(site->QueryInterface(IID_PPV_ARGS(diagnostics.put())));
            tree = diagnostics.as<IVisualTreeService3>();
            BSTR text = nullptr;
            if (SUCCEEDED(diagnostics->GetInitializationData(&text)) && text) {
                options = parse({text, SysStringLen(text)});
                SysFreeString(text);
            }
            log(options, L"loaded");
            // The tree arrives on the UI thread, which waits for this call to end.
            AddRef();
            HANDLE thread = CreateThread(nullptr, 0, [](void* p) -> DWORD {
                winrt::com_ptr<Watcher> self, old;
                self.attach(static_cast<Watcher*>(p));
                {
                    std::scoped_lock lock(g_lock);
                    old = std::exchange(current(), self);
                }
                if (old) old->tree->UnadviseVisualTreeChange(old.get());
                HRESULT hr = self->tree->AdviseVisualTreeChange(self.get());
                log(self->options, L"advise " + std::to_wstring(static_cast<long>(hr)));
                return 0;
            }, this, 0, nullptr);
            if (thread) CloseHandle(thread); else Release();
            return S_OK;
        } catch (...) {
            return winrt::to_hresult();
        }
    }
    HRESULT STDMETHODCALLTYPE GetSite(REFIID id, void** out) noexcept override {
        return diagnostics ? diagnostics->QueryInterface(id, out) : E_FAIL;
    }
    HRESULT STDMETHODCALLTYPE OnVisualTreeChange(ParentChildRelation relation, VisualElement element, VisualMutationType type) noexcept override {
        // An error here would stop all further calls.
        try {
            if (type != Add) {
                originals().erase(element.Handle);
                return S_OK;
            }
            std::wstring_view kind(element.Type ? element.Type : L""), name(element.Name ? element.Name : L"");
            bool border = kind == L"Windows.UI.Xaml.Controls.Border";
            // The overlay is a second sheet of colour over a part of the Start menu.
            bool overlay = border && name == L"AcrylicOverlay";
            bool start = border && name == L"AcrylicBorder";
            bool taskbar = kind == L"Windows.UI.Xaml.Shapes.Rectangle" && name == L"BackgroundFill";
            if (!overlay && !start && !taskbar) return S_OK;
            if (options.mode == Mode::Start && taskbar) return S_OK;
            if (options.mode == Mode::Taskbar && !taskbar) return S_OK;
            winrt::Windows::Foundation::IInspectable object;
            winrt::check_hresult(diagnostics->GetIInspectableFromHandle(element.Handle, reinterpret_cast<::IInspectable**>(winrt::put_abi(object))));
            if (taskbar && !on_taskbar(object.as<wux::DependencyObject>())) return S_OK;
            auto panel = object.try_as<wux::Controls::Border>();
            auto shape = object.try_as<wux::Shapes::Shape>();
            if (!panel && !shape) return S_OK;
            auto saved = originals().find(element.Handle);
            wux::Media::Brush brush{nullptr};
            if (options.mode == Mode::Off) {
                if (saved == originals().end()) return S_OK;
                brush = saved->second;
                originals().erase(saved);
            } else {
                if (saved == originals().end()) originals().emplace(element.Handle, panel ? panel.Background() : shape.Fill());
                brush = overlay ? wux::Media::SolidColorBrush({0, 0, 0, 0}).as<wux::Media::Brush>() : blur(object.as<wux::UIElement>());
            }
            if (panel) panel.Background(brush); else shape.Fill(brush);
            log(options, (options.mode == Mode::Off ? L"restored " : L"changed ") + std::wstring(name));
        } catch (...) {
            log(options, L"error " + std::to_wstring(static_cast<long>(winrt::to_hresult())));
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnElementStateChanged(InstanceHandle, VisualElementState, LPCWSTR) noexcept override {
        return S_OK;
    }
    wux::Media::Brush blur(wux::UIElement const& element) const {
        auto compositor = wux::Hosting::ElementCompositionPreview::GetElementVisual(element).Compositor();
        auto brush = winrt::make<BlurBrush>(compositor, static_cast<float>(options.tint), options.dark ? 0.f : 1.f);
        BYTE c = options.dark ? 32 : 243;
        // Shown if the effect cannot be made, so it must be readable.
        brush.as<wux::Media::XamlCompositionBrushBase>().FallbackColor({255, c, c, c});
        return brush.as<wux::Media::Brush>();
    }
    winrt::com_ptr<IXamlDiagnostics> diagnostics;
    winrt::com_ptr<IVisualTreeService3> tree;
    Options options;
};
struct Factory : winrt::implements<Factory, IClassFactory, winrt::non_agile> {
    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown* outer, REFIID id, void** out) noexcept override {
        if (outer) return CLASS_E_NOAGGREGATION;
        try {
            return winrt::make<Watcher>()->QueryInterface(id, out);
        } catch (...) {
            return winrt::to_hresult();
        }
    }
    HRESULT STDMETHODCALLTYPE LockServer(BOOL) noexcept override { return S_OK; }
};
STDAPI DllGetClassObject(REFCLSID id, REFIID iid, void** out) {
    *out = nullptr;
    if (id != CLSID_Blur) return CLASS_E_CLASSNOTAVAILABLE;
    try {
        return winrt::make<Factory>()->QueryInterface(iid, out);
    } catch (...) {
        return winrt::to_hresult();
    }
}
// Its brushes stay in use until the process ends.
STDAPI DllCanUnloadNow() { return S_FALSE; }
BOOL WINAPI DllMain(HINSTANCE module, DWORD reason, void*) {
    if (reason == DLL_PROCESS_ATTACH) DisableThreadLibraryCalls(module);
    return TRUE;
}
