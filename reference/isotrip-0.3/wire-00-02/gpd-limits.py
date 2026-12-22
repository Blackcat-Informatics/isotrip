"""Run python3 gpd-limits.py to exercise §12.1 digit limits without writing fixtures."""
import sys
sys.dont_write_bytecode = True
import gpd

big = '9' * 1024
over = big + '0'
integer = ['integer']
scaled = ['scaled', '1', '-' + big, big]
rational = ['rational']
ratio = '-' + big + '/1' + '0' * 1023  # coprime 1024-digit components
passed = refused = 0


def project(t, token, csv=False):
    source = token.encode()
    profile, media = (2, 'text/csv') if csv else (1, 'application/json')
    schema = ['sequence', ['record', ['v', '!', t]]] if csv else t
    binding = gpd.contract(source, profile, schema)
    return gpd.validate([(profile, media, source), (4, 'application/json', binding)])[1]


def roundtrip(t, token, expected, csv=False):
    global passed
    v = project(t, token, csv)
    assert v[3] == ([[[expected]]] if csv else expected)
    assert gpd.validate(gpd.inverse(v)) == {1: v}
    passed += 1


def limit(t, token, csv=False):
    global refused
    try:
        project(t, token, csv)
    except ValueError as error:
        assert str(error) == 'E_LIMIT', error
        refused += 1
    else:
        raise AssertionError('Expected E_LIMIT for ' + t[0])


roundtrip(integer, '-' + big, '-' + big)
roundtrip(integer, '+' + big, big, csv=True)
roundtrip(['range', '-' + big, big], '-' + big, '-' + big)
# Re-emitting an integral source adds a decimal point and one fractional digit.
roundtrip(scaled, '1' * 1023, '1' * 1023 + '0')
roundtrip(scaled, '-' + big[:-1] + '.9', '-' + big)
roundtrip(scaled, '+' + big[:-1] + '.9', big, csv=True)
roundtrip(['scaled', '38', '0', big], '0' * 1023 + '1', '1' + '0' * 38, csv=True)
roundtrip(rational, gpd.enc(ratio), ratio)

limit(integer, '-' + over)
limit(['range', '-' + over, '0'], '0')
limit(scaled, '1' * 1024)  # input fits but the scale adds a coefficient digit
limit(scaled, '0.' + '0' * 1024)
limit(rational, gpd.enc(over + '/1'))
limit(rational, gpd.enc('1/' + over))
limit(rational, gpd.enc(over + '/' + over))  # budget before reduction
print(f'GPD digit boundaries passed {passed} typed round trips and {refused} E_LIMIT refusals.')
