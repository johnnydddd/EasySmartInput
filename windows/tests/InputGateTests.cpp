#include "../tsf/InputGate.h"
#include <cassert>
#ifdef _WIN32
#include "../tsf/KeyEditSession.h"
#endif

int main() {
    using namespace esi;
    InputGate gate;
    const KeyState letter{Key::Printable};
    for (auto field : {Field::Unknown, Field::ReadOnly, Field::Password}) {
        gate.focus(field);
        assert(!gate.test(letter));
        assert(!gate.prepare(letter).run([] { assert(false); return true; }));
    }
    gate.focus(Field::Editable);
    assert(!gate.test({Key::Shortcut, true, true}));
    assert(!gate.test({Key::Editing}));
    assert(gate.test({Key::Editing, true}));
    assert(!gate.test({Key::CandidateNavigation, true}));
    assert(gate.test({Key::CandidateNavigation, true, true}));

    auto old = gate.prepare(letter);
    gate.blur();
    gate.focus(Field::Editable);
    int edits = 0;
    auto apply = [&] { ++edits; return true; };
    assert(!old.run(apply));
    assert(gate.test(letter) && gate.test(letter));
    auto first = gate.prepare(letter);
    assert(first.run(apply));
    assert(!first.run(apply));
    assert(gate.prepare(letter).run(apply)); // legitimate key repeat
    assert(edits == 2);

    auto pending = gate.prepare(letter);
    assert(!pending.run([&] {
        assert(!gate.test(letter));
        gate.blur();
        return pending.current();
    }));
    assert(!gate.test(letter));
    gate.focus(Field::Editable);
    try {
        gate.prepare(letter).run([]() -> bool { throw 1; });
        assert(false);
    } catch (int) {}
    assert(gate.test(letter));
#ifdef _WIN32
    auto session = Microsoft::WRL::Make<KeyEditSession>(gate, letter,
        [&](TfEditCookie, const InputGate::Edit&) { return apply(); });
    assert(session && session->DoEditSession(0) == S_OK);
    assert(session->DoEditSession(0) == S_FALSE);
    assert(edits == 3);
#endif
}
