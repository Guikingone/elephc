<?php
class P {
    public function __construct(private object $component) {}
    public function get(string $name) {
        if ($this->component instanceof \ArrayAccess && isset($this->component[$name])) {
            return $this->component[$name];
        }
        return "none";
    }
}
echo (new P(new ArrayObject(["a" => "A"])))->get("a"), (new P(new ArrayObject([])))->get("z"), "\n";
