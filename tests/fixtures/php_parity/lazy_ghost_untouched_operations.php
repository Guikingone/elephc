<?php
class U { private ?int $id = null; private ?string $name = null; private array $roles = []; function getId(): ?int { return $this->id; } function name(): ?string { return $this->name; } }
class P { private ?int $id = null; private ?string $t = null; private ?U $author = null; private ?object $c = null; function getAuthor(): ?U { return $this->author; } }
class Acc { static function make(ReflectionProperty $r): self { $n = $r->getName(); $k = $r->isPrivate() ? "\0" . ltrim($r->getDeclaringClass()->getName(), '\\') . "\0" . $n : ($r->isProtected() ? "\0*\0" . $n : $n); return new self($r, $k); }
 function __construct(private ReflectionProperty $r, private string $key) {}
 function set(object $o, mixed $v): void { $this->r->setRawValueWithoutLazyInitialization($o, $v); }
 function get(object $o): mixed { return ((array) $o)[$this->key] ?? null; } }
function st($l, $u) { echo $l, ' ', (new ReflectionClass($u))->isUninitializedLazyObject($u) ? 'lazy' : 'INIT', "\n"; }
$rc = new ReflectionClass(U::class); $acc = [];
foreach ($rc->getProperties() as $p) $acc[$p->getName()] = Acc::make($p);
$ident = ['id' => 4];
$u = $rc->newLazyGhost(static function (object $o) use ($ident, $acc): void { echo "[load]"; $acc['name']->set($o, 'jane'); $acc['id']->set($o, $ident['id']); }, ReflectionClass::SKIP_INITIALIZATION_ON_SERIALIZE);
foreach ($ident as $k => $v) $acc[$k]->set($u, $v); st('id', $u);
$prc = new ReflectionClass(P::class); $post = $prc->newInstanceWithoutConstructor(); $pa = Acc::make($prc->getProperty('author'));
$pa->set($post, $u); st('author', $u);
var_dump($acc['id']->get($u)); st('cast', $u);
var_dump($pa->get($post) === $u); st('postcast', $u);
$oid = spl_object_id($u); $h = spl_object_hash($u); st('oid', $u);
$x = new stdClass; var_dump($x === $post->getAuthor(), $post->getAuthor() instanceof U, $u::class, get_debug_type($u), is_object($u), is_callable($u), (bool) $u); st('ops', $u);
$wm = new WeakMap; $wm[$u] = 1; $wr = WeakReference::create($u); $wr->get(); $ss = new SplObjectStorage; $ss[$u] = 1; st('weak', $u);
$m = 'getAuthor'; [$post, $m](); call_user_func([$post, 'getAuthor']); st('call', $u);
$f = function (P $p) { return $p; }; $args = ['post' => $post]; $f(...array_values($args)); st('spread', $u);
$s = serialize($post); echo strlen($s), "\n"; st('serialize', $u);
$cl = clone $post; st('clonepost', $u);
is_iterable($u); is_countable($u); method_exists($u, 'getId'); property_exists($u, 'id'); st('exists', $u);
$g = fn(object $o): ?object => $o; $g($u); st('objparam', $u);
in_array($u, [$x], true); array_search($u, [$u], true); st('inarr', $u);
var_dump($u->getId()); st('getId', $u);
var_dump($u->name()); st('name', $u);
