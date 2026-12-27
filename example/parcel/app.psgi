use v5.36;
use ParcelDesk;
use Plack::Middleware::Head;

Plack::Middleware::Head->wrap(ParcelDesk::build(+{}));
