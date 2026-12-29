#pragma once

#include <memory>

namespace esi {

enum class Field { Unknown, Password, ReadOnly, Editable };
enum class Key { Other, Printable, Editing, CandidateNavigation, Shortcut };

struct KeyState {
    Key key;
    bool composing = false;
    bool candidates = false;
};

// One gate per TSF service, confined to its apartment. Never retain a document
// pointer in a callback. Rebinding even the same context invalidates old work.
class InputGate {
    struct Focus {
        Field field;
        bool active = true;
        bool busy = false;
        explicit Focus(Field value) : field(value) {}
    };
    std::shared_ptr<Focus> focus_;

public:
    ~InputGate() { blur(); }
    InputGate() = default;
    InputGate(const InputGate&) = delete;
    InputGate& operator=(const InputGate&) = delete;

    void blur() noexcept {
        if (focus_) focus_->active = false;
        focus_.reset();
    }

    void focus(Field field) {
        blur();
        focus_ = std::make_shared<Focus>(field);
    }

    bool test(KeyState state) const noexcept {
        if (!focus_ || focus_->busy || focus_->field != Field::Editable) return false;
        switch (state.key) {
            case Key::Printable: return true;
            case Key::Editing: return state.composing;
            case Key::CandidateNavigation: return state.candidates;
            default: return false;
        }
    }

    class Edit {
        std::weak_ptr<Focus> focus_;
        bool used_ = false;
        friend class InputGate;
        explicit Edit(const std::shared_ptr<Focus>& focus) : focus_(focus) {}

    public:
        Edit(const Edit&) = delete;
        Edit& operator=(const Edit&) = delete;

        bool current() const noexcept {
            auto focus = focus_.lock();
            return focus && focus->active;
        }

        template<class Apply>
        bool run(Apply&& apply) {
            if (used_) return false;
            used_ = true;
            auto focus = focus_.lock();
            if (!focus || !focus->active || focus->busy) return false;
            focus->busy = true;
            struct Reset {
                Focus& focus;
                ~Reset() { focus.busy = false; }
            } reset{*focus};
            return apply();
        }
    };

    Edit prepare(KeyState state) const {
        return Edit(test(state) ? focus_ : nullptr);
    }
};

} // namespace esi
