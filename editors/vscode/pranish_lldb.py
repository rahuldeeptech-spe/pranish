import lldb


def field(value, name):
    return value.GetNonSyntheticValue().GetChildMemberWithName(name)


def text(value, _):
    size = field(value, "n").GetValueAsSigned()
    if size <= 0:
        return '""'
    error = lldb.SBError()
    data = value.GetProcess().ReadMemory(field(value, "p").GetValueAsUnsigned(), min(size, 200), error)
    if error.Fail():
        return "?"
    return '"' + data.decode("utf-8", "replace") + '"' + ("..." if size > 200 else "")


def length(value, _):
    return "%d items" % field(value, "n").GetValueAsSigned()


class Items:
    def __init__(self, value, _):
        self.value = value
        self.update()

    def update(self):
        self.first = self.value.GetChildMemberWithName("p")
        self.size = max(0, min(self.value.GetChildMemberWithName("n").GetValueAsSigned(), 10000))

    def has_children(self):
        return True

    def num_children(self):
        return self.size

    def get_child_index(self, name):
        return int(name.strip("[]"))

    def get_child_at_index(self, index):
        if index < 0 or index >= self.size:
            return None
        kind = self.first.GetType().GetPointeeType()
        return self.first.CreateChildAtOffset("[%d]" % index, index * kind.GetByteSize(), kind)


def __lldb_init_module(debugger, _):
    for command in (
        "type summary add -w pranish -F %s.text pn_str" % __name__,
        "type synthetic add -w pranish -l %s.Items -x '^L_'" % __name__,
        "type summary add -w pranish -e -F %s.length -x '^L_'" % __name__,
        "type category enable pranish",
    ):
        debugger.HandleCommand(command)
